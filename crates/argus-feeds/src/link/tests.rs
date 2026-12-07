use super::*;

#[test]
fn keeps_clean_https_url() {
    let url = "https://www.federalreserve.gov/newsevents/pressreleases/monetary20261209a.htm";

    assert_eq!(normalize_url(url).as_deref(), Some(url));
}

#[test]
fn lowercases_host_and_drops_default_port() {
    assert_eq!(
        normalize_url("HTTPS://WWW.Bea.GOV:443/news/2026/gdp").as_deref(),
        Some("https://www.bea.gov/news/2026/gdp")
    );
}

#[test]
fn trims_whitespace_around_cdata_links() {
    assert_eq!(
        normalize_url("\n   https://www.bea.gov/news/2026/gdp  \n").as_deref(),
        Some("https://www.bea.gov/news/2026/gdp")
    );
}

#[test]
fn drops_fragment() {
    assert_eq!(
        normalize_url("https://www.sec.gov/newsroom/2026-124#summary").as_deref(),
        Some("https://www.sec.gov/newsroom/2026-124")
    );
}

#[test]
fn drops_tracking_params_and_keeps_the_rest() {
    assert_eq!(
        normalize_url("https://example.gov/release?id=7&utm_source=rss&UTM_Medium=feed&fbclid=x")
            .as_deref(),
        Some("https://example.gov/release?id=7")
    );
}

#[test]
fn removes_query_left_empty_by_tracking_params() {
    assert_eq!(
        normalize_url("https://example.gov/release?utm_source=rss&gclid=abc").as_deref(),
        Some("https://example.gov/release")
    );
}

#[test]
fn keeps_original_encoding_of_remaining_params() {
    assert_eq!(
        normalize_url("https://example.gov/search?q=gdp%20report&utm_campaign=x").as_deref(),
        Some("https://example.gov/search?q=gdp%20report")
    );
}

#[test]
fn variants_of_one_article_share_a_key() {
    let variants = [
        "https://www.bea.gov/news/2026/gdp",
        "https://WWW.BEA.GOV/news/2026/gdp#top",
        "https://www.bea.gov:443/news/2026/gdp?utm_source=rss",
        " https://www.bea.gov/news/2026/gdp ",
    ];

    let keys: Vec<_> = variants.iter().map(|url| normalize_url(url)).collect();

    assert!(keys.iter().all(|key| key == &keys[0]));
    assert!(keys[0].is_some());
}

#[test]
fn rejects_anything_but_https() {
    for url in [
        "http://www.bea.gov/news/2026/gdp",
        "ftp://www.bea.gov/file.txt",
        "javascript:alert(1)",
        "mailto:press@example.gov",
    ] {
        assert_eq!(normalize_url(url), None, "{url}");
    }
}

#[test]
fn rejects_credentials_in_url() {
    assert_eq!(
        normalize_url("https://user:secret@example.gov/release"),
        None
    );
}

#[test]
fn rejects_text_that_is_not_a_url() {
    for url in ["", "   ", "not a url", "/news/2026/gdp"] {
        assert_eq!(normalize_url(url), None, "{url:?}");
    }
}
