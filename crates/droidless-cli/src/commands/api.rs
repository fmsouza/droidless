//! `droidless api`.

use std::path::Path;

use droidless_core::{Error, Result, Stage, fs, quoted, render_json};
use droidless_http::{
    Body, CHUNK, Media, Method, Protocol, Request, Response, SIMPLE_LIMIT, api_error, api_url,
    pages, shown_path, shown_url, upload,
};
use droidless_play::verify_upload;
use serde_json::json;

use crate::cli::ApiArgs;
use crate::context::Context;

/// The most pages `--paginate` follows.
const PAGE_LIMIT: usize = 1000;
/// The most characters of a typed content type an error shows.
const MAX_CONTENT_TYPE: usize = 64;

/// `droidless api`: one request to a Google Play API host, with the account's credential.
///
/// # Errors
///
/// Fails in the `usage` stage for an unknown method, a host that is not Google Play's, a body
/// that is not JSON, `--paginate` with a method other than `GET` or with `--upload`, `--upload`
/// without `POST` and an `/upload/` path, or a content type with a line break; in the `account`
/// stage when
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
    if args.paginate && args.upload.is_some() {
        return Err(
            Error::new(Stage::Usage, "--paginate does not go with --upload")
                .with_fix("leave out --paginate"),
        );
    }
    if args.paginate && method != Method::Get {
        return Err(Error::new(Stage::Usage, "--paginate is for GET only")
            .with_fix("leave out --paginate, or use GET"));
    }
    let request = Request::new(method, url).body(body);
    if let Some(file) = &args.upload {
        return send_upload(context, args, method, &request, file, scope);
    }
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

/// `--upload`: the file goes to an `/upload/` target, with `--input` as its metadata.
fn send_upload(
    context: &mut Context<'_>,
    args: &ApiArgs,
    method: Method,
    request: &Request,
    file: &Path,
    scope: &'static str,
) -> Result<()> {
    if method != Method::Post || !request.url.path().starts_with("/upload/") {
        return Err(Error::new(
            Stage::Usage,
            "--upload needs POST and a path that starts with /upload/",
        )
        .with_fix("use a target such as /upload/androidpublisher/v3/…"));
    }
    if args.content_type.contains(['\r', '\n']) {
        return Err(Error::new(
            Stage::Usage,
            format!(
                "the content type {} holds a line break",
                quoted(&args.content_type, MAX_CONTENT_TYPE)
            ),
        )
        .with_fix("give a media type such as application/octet-stream"));
    }
    let mut opened = fs::open(file)?;
    if args.dry.dry_run {
        let resumable = args.resumable || opened.len() > SIMPLE_LIMIT;
        let protocol = match (&request.body, resumable) {
            (_, true) => "resumable",
            (Body::Json(_), false) => "multipart",
            _ => "media",
        };
        let url = shown_url(&request.url);
        return context.ui.result(
            &format!("Would upload {} to {url}.", file.display()),
            &json!({
                "dryRun": true,
                "method": method.as_str(),
                "url": url,
                "upload": {
                    "file": file.display().to_string(),
                    "bytes": opened.len(),
                    "protocol": protocol,
                },
            }),
        );
    }
    let client = context.api()?;
    let scopes = [scope];
    let mut send = |request: Request| client.send(request, &scopes);
    let response = upload(
        &mut send,
        request,
        Media {
            file: &mut opened,
            content_type: &args.content_type,
            max_size: None,
            protocol: if args.resumable {
                Protocol::Resumable
            } else {
                Protocol::Auto
            },
            chunk: CHUNK,
        },
    )?;
    if let Ok(answer) = response.json() {
        verify_upload(file, &answer)?;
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
            context.ui.bytes(&response.body)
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
