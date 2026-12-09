//! Sample data for `bizkit dev seed`: one contact form and the scripts it
//! asks for.

use anyhow::Context as _;
use bizkit_core::db::Db;
use bizkit_core::seed::{ScriptRequest, Seed};
use serde_json::json;

use crate::domain::{BotCheck, DEFAULT_MIN_FILL_MS, FieldDef, FieldKind};
use crate::hooks::{FORM, PRE_VALIDATE, SUBMISSION_CREATED};
use crate::module::FEATURE;
use crate::store::{self, NewForm};

const FORM_NAME: &str = "Contact";

const PRE_VALIDATE_SOURCE: &str = "const BLOCKED = ['casino', 'crypto'];

export default function (input) {
  const message = (input.fields.message || [''])[0].toLowerCase();
  const word = BLOCKED.find((blocked) => message.includes(blocked));
  if (word) {
    return { action: 'reject', errors: { message: [`must not mention ${word}`] } };
  }
}
";

fn field(name: &str, kind: FieldKind, required: bool) -> FieldDef {
    FieldDef {
        name: name.to_owned(),
        label: None,
        kind,
        required,
        max_length: None,
        options: Vec::new(),
        multiple: false,
    }
}

fn submission_created_source(sink_url: &str) -> anyhow::Result<String> {
    let url = serde_json::to_string(sink_url)?;
    Ok(format!(
        "export default async function (input, ctx) {{
  await ctx.fetch({url}, {{
    method: 'POST',
    json: {{ form: input.form.name, submission: input.submission.id, data: input.submission.data }},
  }});
}}
"
    ))
}

pub(crate) async fn seed(db: &Db, seed: &mut Seed) -> anyhow::Result<()> {
    let scope = seed.project_scope();
    let fields = [
        field("name", FieldKind::Text, true),
        field("email", FieldKind::Email, true),
        field("message", FieldKind::Text, false),
    ];
    let new = NewForm {
        name: FORM_NAME,
        enabled: true,
        redirect_url: None,
        fields: &fields,
        bot_check: BotCheck::Honeypot,
        min_fill_ms: DEFAULT_MIN_FILL_MS,
    };
    let mut tx = db.write().await?;
    let id = store::create_form(&mut tx, &scope, &new, seed.now())
        .await
        .context("creating the seeded form")?;
    tx.commit().await?;
    let form = store::get_form(db, &scope, id)
        .await?
        .context("the seeded form is missing after it was created")?;

    let ns = &seed.team().ns;
    let sink_name = format!("seed-{ns}-form");
    let sink_url = format!("{}/__test/sink/{sink_name}", seed.base_url());
    let target_id = id.to_string();
    let requests = [
        (PRE_VALIDATE.id, "Block spam words", PRE_VALIDATE_SOURCE.to_owned()),
        (SUBMISSION_CREATED.id, "Post to the sink", submission_created_source(&sink_url)?),
    ];
    for (hook, name, source) in requests {
        seed.request_script(ScriptRequest {
            target_kind: FORM.id.to_owned(),
            target_id: target_id.clone(),
            hook: hook.to_owned(),
            name: name.to_owned(),
            source,
        });
    }
    let endpoint = format!("{}/f/{}", seed.base_url(), form.public_key);
    seed.record(
        FEATURE,
        json!({
            "form": { "id": id, "name": form.name, "public_key": form.public_key },
            "submit_url": endpoint,
            "sink": { "name": sink_name, "url": sink_url },
        }),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sink_url_is_a_js_string_literal() {
        let source = submission_created_source("http://x.test/a\"b").unwrap();
        assert!(source.contains(r#"ctx.fetch("http://x.test/a\"b", {"#), "{source}");
    }
}
