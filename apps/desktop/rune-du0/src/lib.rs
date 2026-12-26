//! Temporary DU0 candidate; reuse the existing D1/D2 pure Rust contracts.
//! Explicit paths avoid adding GPUI, storage or runtime to this candidate.
#[path = "../../src/client.rs"]
pub mod client;
#[path = "../../src/navigation.rs"]
pub mod navigation;
pub mod refresh;

#[cfg(test)]
mod candidate_tests {
    use super::{
        client::ClientState,
        navigation::{CONNECTION, DATA_SOURCE, Page, REAL_OPERATIONS, Workbench},
    };

    #[test]
    fn six_pages_preserve_the_same_synthetic_source() {
        let mut nav = Workbench::default();
        let client = ClientState::new(Some(1));
        let initial = client.snapshot().unwrap().clone();
        for page in Page::ALL {
            nav.navigate(page);
            assert_eq!(nav.page(), page);
            assert_eq!(client.snapshot(), Some(&initial));
        }
        assert_eq!(DATA_SOURCE, "SYNTHETIC DEMO");
        assert_eq!(CONNECTION, "Manager not connected");
        assert_eq!(REAL_OPERATIONS, "Real operations unavailable");
    }
}
