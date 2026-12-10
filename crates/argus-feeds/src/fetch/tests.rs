use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use argus_types::{DailyClose, PriceHistory, ScaledPrice};
use jiff::civil::date;

use super::*;
use crate::news::NewsCategory;
use crate::rss_feed::RssFeed;

const LIMIT: usize = 1024;

fn test_limits() -> FetchLimits {
    FetchLimits {
        timeout: Duration::from_millis(500),
        connect_timeout: Duration::from_millis(500),
        max_body_bytes: LIMIT,
        max_redirects: 2,
    }
}

fn plain_http_fetcher() -> HttpFetcher {
    HttpFetcher::build("argus-terminal-test", test_limits(), false).unwrap()
}

fn response(status_line: &str, headers: &str, body: &[u8]) -> Vec<u8> {
    let mut raw =
        format!("HTTP/1.1 {status_line}\r\n{headers}Connection: close\r\n\r\n").into_bytes();
    raw.extend_from_slice(body);
    raw
}

fn ok_with_length(body: &[u8]) -> Vec<u8> {
    response(
        "200 OK",
        &format!("Content-Length: {}\r\n", body.len()),
        body,
    )
}

fn ok_until_close(body: &[u8]) -> Vec<u8> {
    response("200 OK", "", body)
}

async fn read_request(socket: &mut TcpStream) -> String {
    let mut request = Vec::new();
    let mut buffer = [0; 1024];
    while !request.ends_with(b"\r\n\r\n") {
        let read = socket.read(&mut buffer).await.unwrap();
        if read == 0 {
            break;
        }
        request.extend_from_slice(&buffer[..read]);
    }
    String::from_utf8_lossy(&request).into_owned()
}

async fn serve(respond: impl Fn(&str) -> Vec<u8> + Send + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/feed.xml", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let request = read_request(&mut socket).await;
            let _ = socket.write_all(&respond(&request)).await;
        }
    });
    url
}

#[test]
fn default_limits_match_the_contract() {
    assert_eq!(
        FetchLimits::default(),
        FetchLimits {
            timeout: Duration::from_secs(10),
            connect_timeout: Duration::from_secs(5),
            max_body_bytes: 2 * 1024 * 1024,
            max_redirects: 3,
        }
    );
}

#[tokio::test]
async fn returns_body_of_successful_response() {
    let url = serve(|_| ok_with_length(b"<rss/>")).await;

    assert_eq!(plain_http_fetcher().fetch(&url).await.unwrap(), b"<rss/>");
}

#[tokio::test]
async fn reads_body_without_content_length() {
    let url = serve(|_| ok_until_close(b"<rss/>")).await;

    assert_eq!(plain_http_fetcher().fetch(&url).await.unwrap(), b"<rss/>");
}

#[tokio::test]
async fn sends_configured_user_agent() {
    let url = serve(|request| ok_until_close(request.to_ascii_lowercase().as_bytes())).await;

    let echoed = plain_http_fetcher().fetch(&url).await.unwrap();

    assert!(
        String::from_utf8(echoed)
            .unwrap()
            .contains("user-agent: argus-terminal-test\r\n")
    );
}

#[tokio::test]
async fn error_status_is_reported() {
    let url = serve(|_| response("403 Forbidden", "Content-Length: 0\r\n", b"")).await;

    assert_eq!(
        plain_http_fetcher().fetch(&url).await,
        Err(FeedError::Status(403))
    );
}

#[tokio::test]
async fn body_exactly_at_limit_is_accepted() {
    let url = serve(|_| ok_until_close(&[b'x'; LIMIT])).await;

    assert_eq!(plain_http_fetcher().fetch(&url).await.unwrap().len(), LIMIT);
}

#[tokio::test]
async fn declared_oversized_body_is_rejected() {
    let url = serve(|_| ok_with_length(&[b'x'; LIMIT + 1])).await;

    assert_eq!(
        plain_http_fetcher().fetch(&url).await,
        Err(FeedError::TooLarge { limit_bytes: LIMIT })
    );
}

#[tokio::test]
async fn oversized_body_without_content_length_is_cut_off() {
    let url = serve(|_| ok_until_close(&[b'x'; 4 * LIMIT])).await;

    assert_eq!(
        plain_http_fetcher().fetch(&url).await,
        Err(FeedError::TooLarge { limit_bytes: LIMIT })
    );
}

#[tokio::test]
async fn silent_server_times_out() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/feed.xml", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (_socket, _) = listener.accept().await.unwrap();
        tokio::time::sleep(Duration::from_secs(5)).await;
    });

    assert_eq!(
        plain_http_fetcher().fetch(&url).await,
        Err(FeedError::Timeout)
    );
}

#[tokio::test]
async fn follows_redirect_within_limit() {
    let url = serve(|request| {
        if request.starts_with("GET /old ") {
            response(
                "301 Moved Permanently",
                "Location: /feed.xml\r\nContent-Length: 0\r\n",
                b"",
            )
        } else {
            ok_with_length(b"<rss/>")
        }
    })
    .await;
    let old_url = url.replace("/feed.xml", "/old");

    assert_eq!(
        plain_http_fetcher().fetch(&old_url).await.unwrap(),
        b"<rss/>"
    );
}

#[tokio::test]
async fn redirect_loop_stops_at_limit() {
    let url = serve(|_| {
        response(
            "302 Found",
            "Location: /feed.xml\r\nContent-Length: 0\r\n",
            b"",
        )
    })
    .await;

    assert!(matches!(
        plain_http_fetcher().fetch(&url).await,
        Err(FeedError::Network(_))
    ));
}

#[tokio::test]
async fn refused_connection_is_a_network_error() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/feed.xml", listener.local_addr().unwrap());
    drop(listener);

    assert!(matches!(
        plain_http_fetcher().fetch(&url).await,
        Err(FeedError::Network(_))
    ));
}

#[tokio::test]
async fn plain_http_is_refused_by_default() {
    let url = serve(|_| ok_with_length(b"<rss/>")).await;
    let fetcher = HttpFetcher::new("argus-terminal-test", test_limits()).unwrap();

    assert!(matches!(
        fetcher.fetch(&url).await,
        Err(FeedError::Network(_))
    ));
}

#[tokio::test]
async fn fetch_news_parses_the_downloaded_feed() {
    let rss = "<rss version=\"2.0\"><channel><title>t</title><link>https://example.gov/</link>\
               <description>d</description><item><title>FOMC statement</title>\
               <link>https://example.gov/fomc</link>\
               <pubDate>Wed, 09 Dec 2026 19:00:00 GMT</pubDate></item></channel></rss>";
    let url = serve(move |_| ok_with_length(rss.as_bytes())).await;
    let feed = RssFeed::new("Example", &url, NewsCategory::UsMacro);

    let news = plain_http_fetcher().fetch_news(&feed).await.unwrap();

    assert_eq!(news.len(), 1);
    assert_eq!(news[0].title, "FOMC statement");
}

#[tokio::test]
async fn fetch_news_passes_network_errors_through() {
    let url = serve(|_| response("403 Forbidden", "Content-Length: 0\r\n", b"")).await;
    let feed = RssFeed::new("Blocked", &url, NewsCategory::UsMacro);

    assert_eq!(
        plain_http_fetcher().fetch_news(&feed).await,
        Err(FeedError::Status(403))
    );
}

// one close per body, priced at the number the body holds
struct NumberFeed {
    urls: Vec<String>,
}

impl SectorFeed for NumberFeed {
    fn source(&self) -> &str {
        "numbers"
    }

    fn urls(&self, _query: &SectorQuery<'_>) -> Vec<String> {
        self.urls.clone()
    }

    fn parse(
        &self,
        query: &SectorQuery<'_>,
        bodies: Vec<Result<Vec<u8>, FeedError>>,
    ) -> Vec<SymbolHistory> {
        query
            .symbols
            .iter()
            .zip(bodies)
            .map(|(symbol, body)| SymbolHistory {
                symbol: symbol.to_string(),
                history: body.map(|bytes| PriceHistory {
                    closes: vec![DailyClose {
                        date: date(2026, 12, 8),
                        close: ScaledPrice::parse(&String::from_utf8_lossy(&bytes)).unwrap(),
                    }],
                    ..PriceHistory::default()
                }),
            })
            .collect()
    }
}

#[tokio::test]
async fn fetch_histories_passes_bodies_in_url_order() {
    let url = serve(|request| {
        if request.starts_with("GET /first ") {
            ok_with_length(b"1.5")
        } else if request.starts_with("GET /second ") {
            ok_with_length(b"2.5")
        } else {
            response("404 Not Found", "Content-Length: 0\r\n", b"")
        }
    })
    .await;
    let feed = NumberFeed {
        urls: ["/second", "/missing", "/first"]
            .map(|path| url.replace("/feed.xml", path))
            .to_vec(),
    };
    let query = SectorQuery {
        symbols: &["XLK", "XLF", "SPY"],
        sessions: 30,
    };

    let histories = plain_http_fetcher().fetch_histories(&feed, &query).await;

    let closes: Vec<_> = histories
        .iter()
        .map(|history| {
            let result = history.history.as_ref();
            (
                history.symbol.as_str(),
                result.map(|prices| prices.closes[0].close.raw()).ok(),
                result.err().cloned(),
            )
        })
        .collect();
    assert_eq!(
        closes,
        [
            ("XLK", Some(2_500_000), None),
            ("XLF", None, Some(FeedError::Status(404))),
            ("SPY", Some(1_500_000), None),
        ]
    );
}
