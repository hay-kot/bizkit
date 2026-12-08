//! The sign-in form the fake shows when the request has no `login_hint`.

use std::collections::HashMap;

/// A page with an email field that sends the browser back to `authorize`
/// with `login_hint` set.
pub(super) fn sign_in_form(issuer: &str, params: &HashMap<String, String>) -> String {
    let mut fields: Vec<_> = params.iter().filter(|(name, _)| *name != "login_hint").collect();
    fields.sort();
    let hidden = fields.into_iter().fold(String::new(), |mut html, (name, value)| {
        html.push_str("<input type=\"hidden\" name=\"");
        html.push_str(&escape(name));
        html.push_str("\" value=\"");
        html.push_str(&escape(value));
        html.push_str("\">");
        html
    });
    format!(
        "<!doctype html><html><head><title>Fake sign-in</title></head><body>\
         <h1>Fake sign-in</h1>\
         <form method=\"get\" action=\"{}/authorize\">{hidden}\
         <label>Email <input type=\"email\" name=\"login_hint\" required></label>\
         <button type=\"submit\">Sign in</button></form></body></html>",
        escape(issuer)
    )
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_keeps_the_request_and_escapes_it() {
        let params = HashMap::from([("state".to_owned(), "a\"><b".to_owned())]);
        let html = sign_in_form("http://x/__test/oidc", &params);
        assert!(html.contains("value=\"a&quot;&gt;&lt;b\""), "{html}");
        assert!(html.contains("name=\"login_hint\""), "{html}");
        assert!(html.contains("Sign in"), "{html}");
    }
}
