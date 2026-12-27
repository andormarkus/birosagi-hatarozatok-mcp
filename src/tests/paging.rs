use crate::paging::{cut, left, number};

#[test]
fn pages_cover_every_result_once() {
    for total in [0, 1, 25, 26, 60] {
        let all: Vec<u32> = (0..total).collect();
        let last = 1 + left(1, total);
        let mut read = Vec::new();
        for page in 1..=last {
            let results = cut(all.clone(), page);
            assert!(results.len() <= 25);
            assert_eq!(left(page, total), last - page);
            read.extend(results);
        }
        assert_eq!(read, all);
        assert!(cut(all, last + 1).is_empty());
    }
}

#[test]
fn pages_start_at_one() {
    assert_eq!(number(None).unwrap(), 1);
    assert_eq!(number(Some(3)).unwrap(), 3);
    assert!(
        number(Some(0))
            .unwrap_err()
            .to_string()
            .contains("starts at 1")
    );
    assert!(cut(vec![1], u32::MAX).is_empty());
}
