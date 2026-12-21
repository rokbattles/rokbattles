/// Cursor paging payload used by list endpoints.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct CursorPage<T> {
    pub items: Vec<T>,
    pub next_after: Option<String>,
    pub previous_before: Option<String>,
}

/// Builds one page from rows returned by the database query.
///
/// When `before_cursor` is set, the query runs in ascending order, so we reverse
/// rows before returning to keep response order consistent.
pub(crate) fn paginate_cursor_rows<T, F>(
    mut rows: Vec<T>,
    fetched_documents: usize,
    page_size: usize,
    before_cursor: Option<i64>,
    after_cursor: Option<i64>,
    cursor_value: F,
) -> CursorPage<T>
where
    F: Fn(&T) -> i64,
{
    let has_more_in_query_direction = fetched_documents > page_size;
    if has_more_in_query_direction {
        rows.truncate(page_size);
    }

    if before_cursor.is_some() {
        rows.reverse();
    }

    let has_previous =
        after_cursor.is_some() || (before_cursor.is_some() && has_more_in_query_direction);
    let previous_before =
        rows.first().filter(|_| has_previous).map(|row| cursor_value(row).to_string());

    let has_next = before_cursor.is_some() || has_more_in_query_direction;
    let next_after = rows.last().filter(|_| has_next).map(|row| cursor_value(row).to_string());

    CursorPage { items: rows, next_after, previous_before }
}

#[cfg(test)]
mod tests {
    use super::{CursorPage, paginate_cursor_rows};
    use crate::routes::reports::{FETCH_LIMIT, PAGE_SIZE};

    #[test]
    fn paginates_initial_page_without_cursors() {
        let rows = (1..=25).rev().collect::<Vec<_>>();

        let page =
            paginate_cursor_rows(rows.clone(), rows.len(), PAGE_SIZE, None, None, |value| *value);

        assert_eq!(page, CursorPage { items: rows, next_after: None, previous_before: None });
    }

    #[test]
    fn report_page_uses_the_26th_row_only_to_detect_more_results() {
        let rows = (1..=FETCH_LIMIT).rev().collect::<Vec<_>>();
        let fetched = rows.len();

        let page = paginate_cursor_rows(rows, fetched, PAGE_SIZE, None, None, |value| *value);

        assert_eq!(page.items, (2..=26).rev().collect::<Vec<_>>());
        assert_eq!(page.next_after.as_deref(), Some("2"));
        assert_eq!(page.previous_before, None);
    }

    #[test]
    fn paginates_forward_page_with_next_and_previous_tokens() {
        let rows = vec![7_i64, 6, 5, 4];

        let page = paginate_cursor_rows(rows, 4, 3, None, Some(8), |value| *value);

        assert_eq!(
            page,
            CursorPage {
                items: vec![7, 6, 5],
                next_after: Some("5".to_string()),
                previous_before: Some("7".to_string()),
            }
        );
    }

    #[test]
    fn paginates_before_cursor_and_restores_descending_order() {
        let rows = vec![4_i64, 5, 6, 7];

        let page = paginate_cursor_rows(rows, 4, 3, Some(8), None, |value| *value);

        assert_eq!(
            page,
            CursorPage {
                items: vec![6, 5, 4],
                next_after: Some("4".to_string()),
                previous_before: Some("6".to_string()),
            }
        );
    }

    #[test]
    fn terminal_before_page_has_next_but_no_previous_token() {
        let page = paginate_cursor_rows(vec![1_i64, 2], 2, 3, Some(3), None, |value| *value);

        assert_eq!(
            page,
            CursorPage {
                items: vec![2, 1],
                next_after: Some("1".to_string()),
                previous_before: None,
            }
        );
    }

    #[test]
    fn preserves_query_lookahead_when_mapping_skips_rows() {
        let page = paginate_cursor_rows(vec![7_i64, 5], 4, 3, None, Some(8), |value| *value);

        assert_eq!(
            page,
            CursorPage {
                items: vec![7, 5],
                next_after: Some("5".to_string()),
                previous_before: Some("7".to_string()),
            }
        );
    }

    #[test]
    fn entirely_skipped_rows_have_no_cursor_tokens_even_with_lookahead() {
        let page = paginate_cursor_rows(Vec::<i64>::new(), 4, 3, Some(10), None, |value| *value);

        assert_eq!(page, CursorPage { items: Vec::new(), next_after: None, previous_before: None });
    }

    #[test]
    fn paginates_empty_result_without_tokens() {
        let page = paginate_cursor_rows(Vec::<i64>::new(), 0, 3, None, Some(10), |value| *value);

        assert_eq!(page, CursorPage { items: Vec::new(), next_after: None, previous_before: None });
    }
}
