use url::Url;

const TRACKING_PARAMS: [&str; 2] = ["fbclid", "gclid"];

pub fn normalize_url(raw: &str) -> Option<String> {
    let mut url = Url::parse(raw.trim()).ok()?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }

    url.set_fragment(None);
    let kept_query = url.query().map(without_tracking_params);
    url.set_query(kept_query.as_deref().filter(|query| !query.is_empty()));

    Some(url.into())
}

// works on raw pairs so the remaining query keeps its original encoding
fn without_tracking_params(query: &str) -> String {
    query
        .split('&')
        .filter(|pair| !pair.is_empty() && !is_tracking_param(pair))
        .collect::<Vec<_>>()
        .join("&")
}

fn is_tracking_param(pair: &str) -> bool {
    let key = pair
        .split('=')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    key.starts_with("utm_") || TRACKING_PARAMS.contains(&key.as_str())
}

#[cfg(test)]
mod tests;
