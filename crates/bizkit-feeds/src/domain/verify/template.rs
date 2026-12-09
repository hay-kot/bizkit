//! The text a signature covers, written as a template.

/// A template such as `{id}.{timestamp}.{body}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Template(Vec<Part>);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Literal(String),
    Timestamp,
    Id,
    Body,
    EndpointId,
}

/// What a template fills its placeholders with.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fields<'a> {
    pub timestamp: &'a str,
    pub id: &'a str,
    pub endpoint_id: &'a str,
    pub body: &'a [u8],
}

impl Template {
    /// Parses `text`. `{endpoint_id}` is only known to some verifier kinds.
    ///
    /// # Errors
    ///
    /// A message naming the first bad placeholder.
    pub(crate) fn parse(text: &str, allow_endpoint_id: bool) -> Result<Self, String> {
        if text.is_empty() {
            return Err("must not be empty".to_owned());
        }
        let mut parts = Vec::new();
        let mut rest = text;
        while let Some(position) = rest.find(['{', '}']) {
            let (literal, tail) = rest.split_at(position);
            if !literal.is_empty() {
                parts.push(Part::Literal(literal.to_owned()));
            }
            let placeholder = tail.strip_prefix('{').and_then(|inner| inner.split_once('}'));
            let Some((name, after)) = placeholder else {
                return Err("has a brace that is not part of a placeholder".to_owned());
            };
            parts.push(match name {
                "timestamp" => Part::Timestamp,
                "id" => Part::Id,
                "body" => Part::Body,
                "endpoint_id" if allow_endpoint_id => Part::EndpointId,
                other => return Err(format!("has an unknown placeholder {{{other}}}")),
            });
            rest = after;
        }
        if !rest.is_empty() {
            parts.push(Part::Literal(rest.to_owned()));
        }
        Ok(Self(parts))
    }

    pub(crate) fn uses_id(&self) -> bool {
        self.0.contains(&Part::Id)
    }

    pub(crate) fn uses_endpoint_id(&self) -> bool {
        self.0.contains(&Part::EndpointId)
    }

    pub(crate) fn render(&self, fields: &Fields<'_>) -> Vec<u8> {
        let mut out = Vec::with_capacity(fields.body.len() + 64);
        for part in &self.0 {
            match part {
                Part::Literal(text) => out.extend_from_slice(text.as_bytes()),
                Part::Timestamp => out.extend_from_slice(fields.timestamp.as_bytes()),
                Part::Id => out.extend_from_slice(fields.id.as_bytes()),
                Part::EndpointId => out.extend_from_slice(fields.endpoint_id.as_bytes()),
                Part::Body => out.extend_from_slice(fields.body),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_fill_in_and_the_body_stays_raw_bytes() {
        let template = Template::parse("v0:{timestamp}:{body}", false).unwrap();
        let fields = Fields { timestamp: "17", id: "", endpoint_id: "", body: &[0xff, b'x'] };
        assert_eq!(template.render(&fields), [b"v0:17:".as_slice(), &[0xff, b'x']].concat());
        assert!(!template.uses_id());
    }

    #[test]
    fn bad_templates_are_named() {
        for bad in ["", "{nope}", "{body", "body}", "{endpoint_id}.{body}"] {
            assert!(Template::parse(bad, false).is_err(), "{bad}");
        }
        assert!(Template::parse("{endpoint_id}.{id}", true).unwrap().uses_endpoint_id());
    }
}
