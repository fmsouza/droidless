//! `droidless api`.

use std::path::Path;

use droidless_core::{Error, Result, Stage, fs, render_json};
use droidless_http::{
    Body, Method, Request, Response, api_error, api_url, pages, shown_path, shown_url,
};
use serde_json::json;

use crate::cli::ApiArgs;
use crate::context::Context;

/// The most pages `--paginate` follows.
const PAGE_LIMIT: usize = 1000;

/// `droidless api`: one request to a Google Play API host, with the account's credential.
///
/// # Errors
///
/// Fails in the `usage` stage for an unknown method, a host that is not Google Play's, a body
/// that is not JSON or `--paginate` with a method other than `GET`; in the `account` stage when
/// Google refuses the request or its answer cannot be shown; in the `input` stage when a `DELETE`
/// would ask and asking is not allowed.
pub(crate) fn api(context: &mut Context<'_>, args: &ApiArgs) -> Result<()> {
    let method = Method::parse(&args.method).ok_or_else(|| {
        Error::new(
            Stage::Usage,
            format!("{} is not a method droidless sends", args.method),
        )
        .with_fix("use GET, POST, PUT, PATCH or DELETE")
    })?;
    let (url, scope) = api_url(&args.target)?;
    let body = match &args.input {
        Some(file) => Body::Json(read_body(context, file)?),
        None => Body::Empty,
    };
    if args.paginate && method != Method::Get {
        return Err(Error::new(Stage::Usage, "--paginate is for GET only")
            .with_fix("leave out --paginate, or use GET"));
    }
    let request = Request::new(method, url).body(body);
    if args.dry.dry_run {
        return dry_run(context, &request);
    }
    if method == Method::Delete
        && !context.confirm(&format!("Send DELETE {}?", shown_path(request.url.path())))?
    {
        return context.ui.result(
            "Nothing was sent.",
            &json!({"dryRun": false, "sent": false}),
        );
    }
    let client = context.api()?;
    let scopes = [scope];
    if args.paginate {
        let mut send = |request: &Request| client.send(request.clone(), &scopes);
        let documents = pages(&mut send, &request, PAGE_LIMIT)?;
        return show_json(context, &json!(documents));
    }
    let response = client.send(request.clone(), &scopes)?;
    if !response.ok() {
        return Err(api_error(&request, &response));
    }
    show(context, &response)
}

/// The JSON document of the file `-`, the command's input, or a path.
fn read_body(context: &mut Context<'_>, file: &str) -> Result<serde_json::Value> {
    let bytes = if file == "-" {
        context.read_input()?
    } else {
        fs::read(Path::new(file))?
    };
    serde_json::from_slice(&bytes).map_err(|_| {
        Error::new(Stage::Usage, format!("{file} is not JSON"))
            .with_fix("give the request body as one JSON document")
    })
}

fn dry_run(context: &mut Context<'_>, request: &Request) -> Result<()> {
    let url = shown_url(&request.url);
    let method = request.method.as_str();
    context.ui.result(
        &format!("Would send {method} {url}."),
        &json!({"dryRun": true, "method": method, "url": url}),
    )
}

/// What a 2xx answer says: its JSON through `render_json` with the keys sorted, `{}` when it is
/// empty, else the body as it is, which `--json` refuses.
fn show(context: &mut Context<'_>, response: &Response) -> Result<()> {
    if response.body.iter().all(u8::is_ascii_whitespace) {
        return show_json(context, &json!({}));
    }
    match response.json() {
        Ok(document) => show_json(context, &document),
        Err(_) if context.ui.mode() == droidless_core::OutputMode::Human => {
            context.ui.text(&String::from_utf8_lossy(&response.body))
        }
        Err(_) => {
            Err(Error::new(Stage::Account, "the answer is not JSON").with_fix("leave out --json"))
        }
    }
}

fn show_json(context: &mut Context<'_>, document: &serde_json::Value) -> Result<()> {
    let text = render_json(document)?;
    context.ui.text(&text)
}

#[cfg(test)]
#[path = "api_test.rs"]
mod tests;
