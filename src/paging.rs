//! Pages of results, the same size in every tool.

use anyhow::ensure;

/// Fixed, so that an answer stays within what MCP clients accept.
pub const PAGE_SIZE: u32 = 25;

/// The asked page, the first by default.
pub fn number(page: Option<u32>) -> anyhow::Result<u32> {
    let page = page.unwrap_or(1);
    ensure!(page >= 1, "`page` starts at 1.");
    Ok(page)
}

/// How many results come before a page.
pub fn start(page: u32) -> u32 {
    page.saturating_sub(1).saturating_mul(PAGE_SIZE)
}

/// How many pages follow a page.
pub fn left(page: u32, total: u32) -> u32 {
    total.div_ceil(PAGE_SIZE).saturating_sub(page)
}

/// The results of one page.
pub fn cut<T>(results: Vec<T>, page: u32) -> Vec<T> {
    results
        .into_iter()
        .skip(start(page) as usize)
        .take(PAGE_SIZE as usize)
        .collect()
}

#[cfg(test)]
mod tests;
