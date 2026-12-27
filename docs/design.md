# Design

An MCP server over the public search at <https://eakta.birosag.hu/anonimizalt-hatarozatok>, so an assistant can search
rulings and link to their PDFs. The site behaviour below was observed in December 2026 and may change.

## What the site offers

| Purpose | Request |
|---|---|
| Search | `POST /AnonimizaltHatarozat/Search?Area=`, JSON body, no login, cookie or token |
| PDF | `GET /anonimizalt-hatarozat-pdf/?birosagName=…&ugyszam=…&azonosito=…` |
| Drop-down values | no endpoint; embedded in the search page (2.3 MB, 227 KB gzipped, no ETag) |

Behaviour that shapes the design:

- **A wrong drop-down value is not an error**: the site answers "success, 0 hits". Case, accents and spaces must match exactly.
- **An unknown field, a wrong sort value or a list of subjects is ignored**: the site answers with unfiltered results.
- `Count` stops at 10,000, and nothing past the 10,000th hit can be fetched. Page size is at most 100.
- **Only the publication-date sorts give a stable order.** In pages 1-4 (100 rows) of one query, `court_level` repeated 22
  rulings and `newest` 4; identical calls also returned different orders with `court_level`, `newest` and `oldest`.
- Search words are accent-sensitive: `bérleti díj` finds over 10,000 rulings, `berleti dij` finds 1.
- A subject does not include its sub-subjects: `Adóügyek/Helyi adók` has 138, its child `…/Építményadó` 440.
- Case numbers need the last part (`Kfv.35187/2017/8`). The site's help says it is optional, but without it all 5 tested numbers gave 0 hits.
- The three fields with suggestions (authority, outcome, case-law reference) need the **full exact wording**: `helybenhagyás` finds 8, `helybenhag` 0.
- PDFs have a text layer with correct accents in all samples (4 to 10 pages, 6,000 to 25,000 characters). A failed PDF
  request returns status 200 with an HTML error page, so check the content type.

## Design: detail only when needed

1. **Tool definitions** hold the short drop-downs (3 to 11 values) as enums.
2. **`lookup_filter_values`** serves the long ones: court (160), case type (78), subject (299).
3. **Errors and empty results** say how to fix the call, so Claude recovers without having read any list first.

The server checks every drop-down value itself, because the site won't report a wrong one. Matching ignores case, accents
and extra spaces and sends the site's exact spelling (`kuria` becomes `Kúria`). No match, or more than one, is an error with the closest values.

Fields with suggestions are **never rejected**. The lookup tool can search their suggestions too, because the site
needs the exact wording, and an empty result names the closest ones.

## Tools

Three tools, all read-only (`search_guide`, `search_rulings`, `lookup_filter_values`). Names and descriptions are in English, display titles and values are Hungarian. Users are Hungarian,
lay people and legal professionals.

Any client must use the server well without its own prompt, so the advice lives in it:
- **Server instructions** (under 512 characters): what it is, call `search_guide` first, and the rules for answering.
- **`search_guide`** (no parameters, plain text from `src/guide.md`): workflow, Hungarian wording, legal precision,
  filters, answering, and reading in two steps: find by `principle` and `snippet`, then, for legal work or when
  outcome, facts or reasoning matter, the client opens the `pdf_url` of the few key rulings (the server reads none).
- **Hints** in search results: at most 3, most useful first, mostly on page 1: `any_of` wordings without hits (shorten them), other wordings (`any_of`), narrowing
  matches, pages left, `division`; none of these for a `case_number` or `unique_id` lookup.

### 1. `search_rulings`

> Search anonymised Hungarian court rulings (1988 to today), returning summaries with PDF links. Write words in
> Hungarian with accents (inflection is matched automatically); filters combine with AND. Before a first search, call
> `search_guide`.

| Parameter | Type | Description for Claude |
|---|---|---|
| `text` | list of `{words, match, in}` | `match`: `all_words` (default), `adjacent`, `exact`. `in`: `full_text` (default) or `principle` (the ruling's summary of principle) |
| `any_of` | list of 1-10 strings | Alternative wordings of 2-3 words, each searched as `all_words` in the full text with all other filters. One request per wording (first 100 hits each), merged without repeats: most wordings matched, then newest publication |
| `case_number` | string | Full number, e.g. `Kfv.35187/2017/8` |
| `court` | string | e.g. `Kúria`. Lookup: `court` |
| `year_from`, `year_to` | integer | Year of the ruling, 1988 or later |
| `legal_area` | enum, 11 | `polgári jog`, `büntetőjog`, `munkaügy`, … |
| `division` | enum, 5 | `büntető`, `gazdasági`, `közigazgatási`, `munkaügyi`, `polgári` |
| `ruling_type` | enum, 3 | `Ítélet`, `Végzés`, `Egyéb` |
| `category` | enum, 7 | `jogegységi határozatok`, `elvi döntések`, … |
| `case_type` | string | Letter code in the case number, e.g. `Pfv`. Lookup: `case_type` |
| `subject` | string | Full path, e.g. `Adóügyek/Helyi adók`. Excludes sub-subjects. Lookup: `subject` |
| `laws` | list of `{law, section, subsection, in_force_from, in_force_to}` | Laws cited. `law`: abbreviation or citation, e.g. `Ptk`, `2013. évi V. törvény`. `section`: `6:519` |
| `authority` | string | Public authority involved, exact wording. Lookup: `authority` |
| `outcome` | string | How the case ended, exact wording. Lookup: `outcome` |
| `case_law` | string | Case-law reference, e.g. `BH.2008.1`. Lookup: `case_law` |
| `case_subject` | string | Free-text subject of the case; whole words |
| `eu_law` | string | EU law cited, e.g. `93/13/EGK` (12 rulings) or `C-260/18` (1). Rarely filled in, so `text` usually finds more |
| `echr_case_law` | string | European Court of Human Rights case law cited. No tested form matched, so `text` is the better way |
| `unique_id` | string | e.g. `K-KJ-2020-683`; a prefix also matches |
| `include_non_citable` | boolean | Also return rulings marked as not citable. Default false |
| `non_citable_note` | string | Text of the "not citable" note |
| `sort` | enum, 5 | `recently_published` (default), `first_published`, `court_level`, `newest`, `oldest`. Only the first two keep a stable order across pages; with the others the site may repeat or skip rulings |
| `include_laws` | boolean | Add the cited laws to each result, grouped: `{law title: [sections]}`. It makes the response much longer |
| `page` | integer | Default 1. Every page holds 25 rulings |

Result: `total`, `total_is_capped` (true at 10,000), `page`, `has_more`, `hints` and `rulings`. Each ruling has `case_number`,
`court`, `division`, `legal_area`, `year`, `unique_id`, `principle`, `snippet`, `related_rulings`, `non_citable_note` and `pdf_url`.

`hints` appears only when it helps:
- 0 hits, always at least one: words without accents, closest suggestions for `authority` / `outcome` / `case_law`, or which filter to drop or check.
- Other spellings of the `authority` / `outcome` / `case_law` value sent, which the site counts separately.
- Capped total: narrow by year, court or section. A page past the 10,000th hit is an error that says the same.
- `subject` has sub-subjects: their names.

With `any_of`, `total` counts the merged rulings, `wordings` gives each wording's own total, and a hint names the
wordings with more than 100 hits. A failing wording fails the call. The guide asks the model to search broadly, try
several wordings for "find all" questions and say that the list may be incomplete.

### 2. `lookup_filter_values`

> Find valid values for a `search_rulings` filter. `court`, `case_type` and `subject` must be one of these values; the others are suggestions.

| Parameter | Type | Description for Claude |
|---|---|---|
| `filter` | enum | `court`, `case_type`, `subject`, `law`, `authority`, `outcome`, `case_law` |
| `query` | string | Part of the value; case and accents don't matter |
| `parent` | string | `subject` only: list what is directly under this path |
| `page` | integer | Default 1. Every page holds 25 values |

Result: `values`, `total_matches`, `page`, `has_more`, and for subjects `has_children`. `subject` without a query lists the 75
top-level subjects, on three pages.

### PDFs

Every result has a `pdf_url` that opens the original without a login. The server does not download, convert or read PDFs:
many older ones may be scans.

### Example

"Kúria rulings since 2020 on non-material damages under Ptk. 2:52":

1. `search_rulings {text: [{words: "sérelemdíj"}], court: "Kúria", year_from: 2020, laws: [{law: "Ptk", section: "2:52"}]}`
2. Claude answers from the summaries and gives the `pdf_url` of the best results

No lookup call is needed. With `court: "Budapest"`, the error lists the matching courts instead of returning 0 hits.

## Inside the server

- **Values:** loaded from the search page at start, refreshed daily, last good copy kept on disk. A refresh with
  an empty list, or with a long list that got much smaller, is rejected and logged. The site being down never stops the
  server from starting, and only calls that use these values wait for the first load.
- **Answer cache:** site answers are kept in memory for 10 minutes (200 at most), so paging a merged search is
  consistent and repeats no request.
- **Log:** one line per tool call on stderr: tool, arguments, total or error, duration.
- **Cited laws:** grouped by title in results, laws and sections in natural order (2:51, 2:52, 6:142, 6:1000), so the
  output doesn't depend on the site's order; exact repeats are dropped. An empty list is a law cited as a whole (`""`
  inside a list when sections are cited too), and an entry that can't be split is kept whole as the title.
- **Laws:** the abbreviation or title is matched to the site's 268 common laws, and any other citation is built from its text
  (`2013.v.törvény.6:519.§*`). The site ignores the section when a law's internal ID is sent, so a section always uses the text form.
  An ambiguous name is an error with both options: `Ptké` is two laws. A section may hold its paragraph
  (`6:519. § (1)`); one that can't be read is an error, because the site would answer 0 hits.
- **Constitution:** the site files one article both as `alaptörvény.ix.1` and `alaptörvény.ix.cikk.1`, so the text form is
  `alaptörvény.ix.*1`. A whole article is `alaptörvény.i.*`: `alaptörvény.i*` would also find II, III, IV and IX.
- **Page size:** 25 in every tool, so that answers stay within what MCP clients accept. Fixed in the code: neither a setting nor
  a tool parameter. A merged search reads up to 100 hits per wording from the site to rank them, and still answers with 25.
- **Requests:** typed, so an unknown field can't be sent. One at a time with a short pause, a timeout and one retry.
- **Cleaning:** `</br>`, `<strong>`, `Ⓝ` and line breaks are removed from results.

- **Transports:** HTTP by default; `--stdio` serves the same tools over stdin/stdout for the Claude desktop app.
- **Tests:** all in `src/tests/`, which mirrors `src/`: the tests of `src/search/law.rs` are in `src/tests/search/law.rs`.
  Shared sample data is in `fixtures.rs`. New test files must be declared in the `mod.rs` beside them.

## Open site questions

- What "include non-citable" changes: three test searches gave the same count with and without it.
- Which form `echr_case_law` expects (`Delfi AS`, `64569/09`, `23954/10`, `Magyarország` all found nothing), and whether
  `eu_law` matches parts of a value (`93/13` found nothing, `93/13/EGK` 12).
- How the site reacts to sustained use.
