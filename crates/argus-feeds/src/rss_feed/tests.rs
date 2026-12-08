use super::*;

const FED_FEED: &str = "\u{feff}<?xml version=\"1.0\" encoding=\"utf-8\" ?>
<rss version=\"2.0\">
    <channel>
        <title>FRB: Press Release - All Releases</title>
        <link><![CDATA[https://www.federalreserve.gov/feeds/feeds.htm]]></link>
        <description><![CDATA[All recent press releases]]></description>
        <item>
            <title>Federal Reserve Board announces approval of application by First Bancorp</title>
            <link><![CDATA[https://www.federalreserve.gov/newsevents/pressreleases/orders20261204a.htm]]></link>
            <guid><![CDATA[https://www.federalreserve.gov/newsevents/pressreleases/orders20261204a.htm]]></guid>
            <category>Orders on Banking Applications</category>
            <pubDate><![CDATA[Fri, 4 Dec 2026 21:30:00 GMT]]></pubDate>
        </item>
    </channel>
</rss>";

const BEA_FEED: &str = r#"<?xml version="1.0" encoding="us-ascii"?>
<rss version="2.0">
  <channel>
    <title>U.S. Bureau of Economic Analysis</title>
    <link>https://www.bea.gov</link>
    <description>U.S. Bureau of Economic Analysis</description>
    <item name="GDP">
      <dbId>
      </dbId>
      <title>GDP (Second Estimate), Corporate Profits, 3rd Quarter 2026</title>
      <link>https://www.bea.gov/news/2026/gdp-second-estimate-and-corporate-profits-3rd-quarter-2026</link>
      <guid isPermaLink="true">https://www.bea.gov/news/2026/gdp-second-estimate-and-corporate-profits-3rd-quarter-2026</guid>
      <description><![CDATA[<p>Real gross domestic product increased.</p>]]></description>
      <data>
        <main>
          <current>
            <infoDate>2026</infoDate>
          </current>
        </main>
      </data>
      <pubDate>Wed, 02 Dec 2026 08:30:00 EST</pubDate>
    </item>
  </channel>
</rss>"#;

const SEC_FEED: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<rss xmlns:dc="http://purl.org/dc/elements/1.1/" version="2.0" xml:base="https://www.sec.gov/">
  <channel>
    <title>Press Releases</title>
    <link>https://www.sec.gov/</link>
    <description>Official announcements</description>
    <item>
      <title>SEC Charges Nasdaq for Failure to Comply with Listing Rule</title>
      <link>https://www.sec.gov/newsroom/press-releases/2026-122-sec-charges-nasdaq</link>
      <pubDate>Mon, 07 Dec 2026 12:58:00 -0500</pubDate>
      <dc:creator>Press Office</dc:creator>
      <guid isPermaLink="false">9d8c8159-ab02-4df6-b8c6-2bdf7ddd8331</guid>
    </item>
  </channel>
</rss>"#;

fn feed() -> RssFeed {
    RssFeed::new(
        "Federal Reserve Board",
        "https://www.federalreserve.gov/feeds/press_all.xml",
        NewsCategory::UsMacro,
    )
}

fn channel_with_items(items: &str) -> String {
    format!(
        "<rss version=\"2.0\"><channel><title>t</title><link>https://example.gov/</link>\
         <description>d</description>{items}</channel></rss>"
    )
}

fn item(title: &str, link: &str, pub_date: &str) -> String {
    format!("<item><title>{title}</title><link>{link}</link><pubDate>{pub_date}</pubDate></item>")
}

fn parse(body: &str) -> Vec<FetchedNews> {
    feed().parse(body.as_bytes()).unwrap()
}

fn timestamp(text: &str) -> Timestamp {
    text.parse().unwrap()
}

#[test]
fn exposes_source_and_url() {
    let feed = feed();

    assert_eq!(feed.source(), "Federal Reserve Board");
    assert_eq!(
        feed.url(),
        "https://www.federalreserve.gov/feeds/press_all.xml"
    );
}

#[test]
fn parses_fed_feed_with_bom_and_cdata() {
    let news = parse(FED_FEED);

    assert_eq!(
        news,
        vec![FetchedNews {
            url: "https://www.federalreserve.gov/newsevents/pressreleases/orders20261204a.htm"
                .to_string(),
            title: "Federal Reserve Board announces approval of application by First Bancorp"
                .to_string(),
            source: "Federal Reserve Board".to_string(),
            category: NewsCategory::UsMacro,
            sectors: Vec::new(),
            published_at: timestamp("2026-12-04T21:30:00Z"),
        }]
    );
}

#[test]
fn parses_bea_feed_with_custom_elements_and_est_zone() {
    let news = parse(BEA_FEED);

    assert_eq!(news.len(), 1);
    assert_eq!(
        news[0].url,
        "https://www.bea.gov/news/2026/gdp-second-estimate-and-corporate-profits-3rd-quarter-2026"
    );
    assert_eq!(news[0].published_at, timestamp("2026-12-02T13:30:00Z"));
}

#[test]
fn parses_sec_feed_with_numeric_offset() {
    let news = parse(SEC_FEED);

    assert_eq!(news.len(), 1);
    assert_eq!(
        news[0].title,
        "SEC Charges Nasdaq for Failure to Comply with Listing Rule"
    );
    assert_eq!(news[0].published_at, timestamp("2026-12-07T17:58:00Z"));
}

#[test]
fn takes_source_and_category_from_feed_config() {
    let global = RssFeed::new(
        "Example Wire",
        "https://example.gov/rss",
        NewsCategory::Global,
    );

    let news = global.parse(SEC_FEED.as_bytes()).unwrap();

    assert_eq!(news[0].source, "Example Wire");
    assert_eq!(news[0].category, NewsCategory::Global);
    assert!(news[0].sectors.is_empty());
}

#[test]
fn normalizes_item_links() {
    let body = channel_with_items(&item(
        "GDP",
        "https://WWW.BEA.GOV/news/2026/gdp?utm_source=rss#top",
        "Wed, 02 Dec 2026 08:30:00 EST",
    ));

    assert_eq!(parse(&body)[0].url, "https://www.bea.gov/news/2026/gdp");
}

#[test]
fn collapses_whitespace_in_titles() {
    let body = channel_with_items(&item(
        "\n   FOMC   statement\n   ",
        "https://example.gov/fomc",
        "Wed, 09 Dec 2026 19:00:00 GMT",
    ));

    assert_eq!(parse(&body)[0].title, "FOMC statement");
}

#[test]
fn tolerates_wrong_weekday() {
    let body = channel_with_items(&item(
        "GDP",
        "https://example.gov/gdp",
        "Mon, 02 Dec 2026 08:30:00 EST",
    ));

    assert_eq!(
        parse(&body)[0].published_at,
        timestamp("2026-12-02T13:30:00Z")
    );
}

#[test]
fn skips_items_without_usable_link_title_or_date() {
    let date = "Wed, 02 Dec 2026 08:30:00 EST";
    let items = [
        item("Plain http", "http://example.gov/a", date),
        item("Relative link", "/news/a", date),
        item("No scheme", "www.example.gov/news/a", date),
        item("   ", "https://example.gov/no-title", date),
        item("Bad date", "https://example.gov/bad-date", "yesterday"),
        "<item><title>No link</title><pubDate>Wed, 02 Dec 2026 08:30:00 EST</pubDate></item>"
            .to_string(),
        "<item><title>No date</title><link>https://example.gov/no-date</link></item>".to_string(),
        item("Kept", "https://example.gov/kept", date),
    ];

    let news = parse(&channel_with_items(&items.concat()));

    let titles: Vec<_> = news.iter().map(|news| news.title.as_str()).collect();
    assert_eq!(titles, ["Kept"]);
}

#[test]
fn empty_channel_gives_no_news() {
    assert!(parse(&channel_with_items("")).is_empty());
}

#[test]
fn html_error_page_is_a_parse_error() {
    let body = "<!DOCTYPE html><html><head><title>Access Denied</title></head><body></body></html>";

    assert!(matches!(
        feed().parse(body.as_bytes()),
        Err(FeedError::Parse(_))
    ));
}

#[test]
fn truncated_xml_is_a_parse_error() {
    let truncated = &FED_FEED[..FED_FEED.len() / 2];

    assert!(matches!(
        feed().parse(truncated.as_bytes()),
        Err(FeedError::Parse(_))
    ));
}
