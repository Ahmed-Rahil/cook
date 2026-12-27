pub fn status_text(code: i64) -> &'static str {
    match code {
        100 => "Continue",
        101 => "Switching Protocols",
        102 => "Processing",
        103 => "Early Hints",
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        203 => "Non-Authoritative Information",
        204 => "No Content",
        205 => "Reset Content",
        206 => "Partial Content",
        300 => "Multiple Choices",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        402 => "Payment Required",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        406 => "Not Acceptable",
        407 => "Proxy Authentication Required",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        411 => "Length Required",
        412 => "Precondition Failed",
        413 => "Payload Too Large",
        414 => "URI Too Long",
        415 => "Unsupported Media Type",
        416 => "Range Not Satisfiable",
        417 => "Expectation Failed",
        418 => "I'm a Teapot",
        422 => "Unprocessable Entity",
        425 => "Too Early",
        426 => "Upgrade Required",
        428 => "Precondition Required",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        451 => "Unavailable For Legal Reasons",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        505 => "HTTP Version Not Supported",
        _ => "Unknown",
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
use super::status_text;
use crate::stdlib::json::{parse_json, stringify_json};
use crate::value::{map_get, map_set, Value};
use crate::vm::VM;
use std::cell::RefCell;
use std::io::{self, Cursor, Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

const MAX_REDIRECTS: usize = 5;
const MAX_HEADER_BYTES: usize = 1024 * 1024;
const CLIENT_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const CLIENT_READ_TIMEOUT: Duration = Duration::from_secs(30);
const CLIENT_WRITE_TIMEOUT: Duration = Duration::from_secs(15);
const SERVER_READ_TIMEOUT: Duration = Duration::from_secs(5);
const SERVER_WRITE_TIMEOUT: Duration = Duration::from_secs(5);


#[derive(Debug, Clone)]
struct ParsedUrl {
    scheme: String,
    host: String,
    port: u16,
    path: String,
    target: String,
    is_ipv6: bool,
}

impl ParsedUrl {
    fn host_header(&self) -> String {
        let default_port = if self.scheme == "https" { 443 } else { 80 };
        let host_fmt = if self.is_ipv6 {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        if self.port == default_port {
            host_fmt
        } else {
            format!("{host_fmt}:{}", self.port)
        }
    }

    fn connect_addr(&self) -> String {
        if self.is_ipv6 {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    fn same_origin(&self, other: &ParsedUrl) -> bool {
        self.scheme == other.scheme
            && self.host.eq_ignore_ascii_case(&other.host)
            && self.port == other.port
    }
}

fn parse_url(raw: &str) -> Result<ParsedUrl, String> {
    let trimmed = raw.trim();
    let (scheme, rest) = if let Some(idx) = trimmed.find("://") {
        let s = trimmed[..idx].to_ascii_lowercase();
        if s != "http" && s != "https" {
            return Err(format!("http: unsupported URL scheme `{s}` (expected http or https)"));
        }
        (s, &trimmed[idx + 3..])
    } else {
        return Err(format!("http: invalid URL `{raw}` (missing http:// or https:// scheme)"));
    };

    let default_port: u16 = if scheme == "https" { 443 } else { 80 };

    // Split authority from path/query/fragment
    let auth_end = rest
        .find(['/', '?', '#'])
        .unwrap_or(rest.len());
    let authority = &rest[..auth_end];
    let after_auth = &rest[auth_end..];

    // Strip userinfo if present (keep host[:port])
    let hostport = authority
        .rsplit_once('@')
        .map(|(_, hp)| hp)
        .unwrap_or(authority);

    let (host, port, is_ipv6) = if hostport.starts_with('[') {
        let close = hostport
            .find(']')
            .ok_or_else(|| format!("http: invalid IPv6 host in URL `{raw}`"))?;
        let h = &hostport[1..close];
        let tail = &hostport[close + 1..];
        let p = if tail.is_empty() {
            default_port
        } else if let Some(port_str) = tail.strip_prefix(':') {
            if port_str.is_empty() {
                default_port
            } else {
                port_str
                    .parse::<u16>()
                    .map_err(|_| format!("http: invalid port `{port_str}` in URL `{raw}`"))?
            }
        } else {
            return Err(format!("http: invalid authority `{authority}` in URL `{raw}`"));
        };
        (h.to_string(), p, true)
    } else if let Some((h, port_str)) = hostport.rsplit_once(':') {
        let p = if port_str.is_empty() {
            default_port
        } else {
            port_str
                .parse::<u16>()
                .map_err(|_| format!("http: invalid port `{port_str}` in URL `{raw}`"))?
        };
        (h.to_string(), p, false)
    } else {
        (hostport.to_string(), default_port, false)
    };

    if host.is_empty() {
        return Err(format!("http: empty host in URL `{raw}`"));
    }

    // Strip fragment from request target
    let target_raw = after_auth
        .split_once('#')
        .map(|(before, _)| before)
        .unwrap_or(after_auth);

    let target = if target_raw.is_empty() {
        "/".to_string()
    } else if target_raw.starts_with('?') {
        format!("/{target_raw}")
    } else {
        target_raw.to_string()
    };

    if target.contains('\r') || target.contains('\n') {
        return Err("http: URL contains illegal CR/LF characters".to_string());
    }

    let path = target
        .split_once('?')
        .map(|(p, _)| p)
        .unwrap_or(&target)
        .to_string();

    Ok(ParsedUrl {
        scheme,
        host,
        port,
        path,
        target,
        is_ipv6,
    })
}

fn resolve_redirect(base: &ParsedUrl, location: &str) -> String {
    let loc = location.trim();
    let lower = loc.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return loc.to_string();
    }
    if loc.starts_with("//") {
        return format!("{}:{loc}", base.scheme);
    }
    if loc.starts_with('/') {
        return format!("{}://{}{loc}", base.scheme, base.host_header());
    }
    let dir = base
        .path
        .rfind('/')
        .map(|idx| &base.path[..=idx])
        .unwrap_or("/");
    format!("{}://{}{dir}{loc}", base.scheme, base.host_header())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(input: &str, plus_as_space: bool) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' if plus_as_space => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_query_string(qs: &str) -> Vec<(String, Value)> {
    let mut entries = Vec::new();
    for pair in qs.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = match pair.split_once('=') {
            Some((k, v)) => (percent_decode(k, true), percent_decode(v, true)),
            None => (percent_decode(pair, true), String::new()),
        };
        map_set(&mut entries, k, Value::Str(v));
    }
    entries
}

fn has_header_ci(headers: &[(String, String)], name: &str) -> bool {
    headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(name))
}

fn get_header_ci<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .rev()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

fn set_header_ci(headers: &mut Vec<(String, String)>, name: String, value: String) {
    if let Some(existing) = headers.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(&name)) {
        existing.1 = value;
    } else {
        headers.push((name, value));
    }
}

fn remove_header_ci(headers: &mut Vec<(String, String)>, name: &str) {
    headers.retain(|(k, _)| !k.eq_ignore_ascii_case(name));
}

fn validate_header_pair(name: &str, value: &str) -> Result<(), String> {
    if name.is_empty()
        || name.contains('\r')
        || name.contains('\n')
        || name.contains(':')
        || value.contains('\r')
        || value.contains('\n')
    {
        return Err(format!("http: invalid header `{name}`"));
    }
    Ok(())
}

fn extract_headers(val: Option<&Value>, fn_name: &str) -> Result<Vec<(String, String)>, String> {
    match val {
        None | Some(Value::Ghost) => Ok(Vec::new()),
        Some(Value::Map(m)) => {
            let mut out = Vec::with_capacity(m.borrow().len());
            for (k, v) in m.borrow().iter() {
                let vs = v.display_str();
                validate_header_pair(k, &vs)?;
                out.push((k.clone(), vs));
            }
            Ok(out)
        }
        Some(other) => Err(format!(
            "http.{fn_name}: expected map for headers, got {}",
            other.type_name()
        )),
    }
}

fn encode_body(val: Option<&Value>, headers: &mut Vec<(String, String)>) -> Result<Vec<u8>, String> {
    match val {
        None | Some(Value::Ghost) => Ok(Vec::new()),
        Some(Value::Str(s)) => Ok(s.as_bytes().to_vec()),
        Some(v @ Value::Map(_)) | Some(v @ Value::List(_)) => {
            let json = stringify_json(v, false)?;
            if !has_header_ci(headers, "content-type") {
                headers.push(("Content-Type".to_string(), "application/json".to_string()));
            }
            Ok(json.into_bytes())
        }
        Some(v) => Ok(v.display_str().into_bytes()),
    }
}

fn find_double_crlf(buf: &[u8], start_at: usize) -> Option<(usize, usize)> {
    let from = start_at.saturating_sub(3);
    if buf.len() >= 4 && from < buf.len() {
        for i in from..=buf.len().saturating_sub(4) {
            if &buf[i..i + 4] == b"\r\n\r\n" {
                return Some((i, i + 4));
            }
        }
    }
    None
}

/// Reads bytes until `\r\n\r\n` is found, draining any bytes in `pending` first.
/// Returns `Ok(None)` on clean EOF with zero bytes read.
/// Returns `Ok(Some((head_without_delim, leftover_body_bytes)))` on success.
fn read_head<R: Read>(
    reader: &mut R,
    pending: &[u8],
) -> Result<Option<(Vec<u8>, Vec<u8>)>, String> {
    let mut buf = pending.to_vec();
    if let Some((head_end, body_start)) = find_double_crlf(&buf, 0) {
        let leftover = buf[body_start..].to_vec();
        buf.truncate(head_end);
        return Ok(Some((buf, leftover)));
    }
    let mut chunk = [0u8; 4096];
    loop {
        let prev_len = buf.len();
        let n = match reader.read(&mut chunk) {
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("http: read error: {e}")),
        };
        if n == 0 {
            if buf.is_empty() {
                return Ok(None);
            }
            return Err("http: unexpected EOF while reading headers".to_string());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some((head_end, body_start)) = find_double_crlf(&buf, prev_len) {
            let leftover = buf[body_start..].to_vec();
            buf.truncate(head_end);
            return Ok(Some((buf, leftover)));
        }
        if buf.len() > MAX_HEADER_BYTES {
            return Err("http: headers exceeded maximum size (1 MiB)".to_string());
        }
    }
}

fn read_line_crlf<R: Read>(reader: &mut R) -> Result<String, String> {
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        let n = match reader.read(&mut byte) {
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("http: read error: {e}")),
        };
        if n == 0 {
            if line.is_empty() {
                return Err("http: unexpected EOF in chunked body".to_string());
            }
            break;
        }
        if byte[0] == b'\n' {
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            break;
        }
        line.push(byte[0]);
        if line.len() > 64 * 1024 {
            return Err("http: chunk header line too long".to_string());
        }
    }
    Ok(String::from_utf8_lossy(&line).into_owned())
}

fn read_chunked_body<R: Read>(reader: &mut R, leftover: &[u8]) -> Result<Vec<u8>, String> {
    let mut combined = Cursor::new(leftover).chain(reader);
    let mut body = Vec::new();

    loop {
        let size_line = read_line_crlf(&mut combined)?;
        let size_part = size_line
            .split_once(';')
            .map(|(s, _)| s)
            .unwrap_or(&size_line)
            .trim();
        if size_part.is_empty() {
            continue;
        }
        let chunk_size = usize::from_str_radix(size_part, 16)
            .map_err(|_| format!("http: invalid chunk size `{size_part}`"))?;
        if chunk_size == 0 {
            // Drain optional trailer headers until empty line
            loop {
                match read_line_crlf(&mut combined) {
                    Ok(line) if line.is_empty() => break,
                    Ok(_) => continue,
                    Err(_) => break,
                }
            }
            break;
        }

        let mut chunk_buf = vec![0u8; chunk_size];
        combined
            .read_exact(&mut chunk_buf)
            .map_err(|e| format!("http: incomplete chunk data: {e}"))?;
        body.extend_from_slice(&chunk_buf);

        // Consume trailing CRLF after chunk payload
        let _ = read_line_crlf(&mut combined);
    }

    Ok(body)
}

fn read_exact_body<R: Read>(reader: &mut R, leftover: &[u8], len: usize) -> Result<Vec<u8>, String> {
    if len == 0 {
        return Ok(Vec::new());
    }
    let mut combined = Cursor::new(leftover).chain(reader).take(len as u64);
    let mut body = Vec::with_capacity(len.min(1024 * 1024));
    combined
        .read_to_end(&mut body)
        .map_err(|e| format!("http: failed reading body: {e}"))?;
    if body.len() < len {
        return Err(format!(
            "http: incomplete body (expected {len} bytes, got {})",
            body.len()
        ));
    }
    Ok(body)
}

fn read_to_eof_body<R: Read>(reader: &mut R, leftover: &[u8]) -> Result<Vec<u8>, String> {
    let mut body = leftover.to_vec();
    reader
        .read_to_end(&mut body)
        .map_err(|e| format!("http: failed reading response body: {e}"))?;
    Ok(body)
}

fn parse_headers_lines(lines: &[&str]) -> Vec<(String, String)> {
    let mut headers = Vec::new();
    for line in lines {
        if let Some((name, val)) = line.split_once(':') {
            let key = name.trim().to_ascii_lowercase();
            let value = val.trim().to_string();
            if !key.is_empty() {
                headers.push((key, value));
            }
        }
    }
    headers
}

fn parse_status_head(head_bytes: &[u8]) -> Result<(i64, Vec<(String, String)>), String> {
    let head_str = String::from_utf8_lossy(head_bytes);
    let mut lines = head_str.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| "http: empty status line".to_string())?;
    let mut parts = status_line.split_whitespace();
    let _version = parts
        .next()
        .ok_or_else(|| format!("http: malformed status line `{status_line}`"))?;
    let code_str = parts
        .next()
        .ok_or_else(|| format!("http: missing status code in `{status_line}`"))?;
    let status = code_str
        .parse::<i64>()
        .map_err(|_| format!("http: invalid status code `{code_str}`"))?;
    let rest: Vec<&str> = lines.collect();
    let headers = parse_headers_lines(&rest);
    Ok((status, headers))
}

struct RawHttpResponse {
    status: i64,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn build_response_value(resp: RawHttpResponse) -> Value {
    let mut header_entries = Vec::new();
    for (k, v) in resp.headers {
        map_set(&mut header_entries, k.to_ascii_lowercase(), Value::Str(v));
    }
    let body_str = String::from_utf8_lossy(&resp.body).into_owned();
    let body_for_json = body_str.clone();
    let ok = (200..=299).contains(&resp.status);

    Value::new_map(vec![
        ("status".to_string(), Value::Int(resp.status)),
        ("ok".to_string(), Value::Bool(ok)),
        ("headers".to_string(), Value::new_map(header_entries)),
        ("body".to_string(), Value::Str(body_str)),
        (
            "json".to_string(),
            Value::new_native("http.response.json", move |_vm, _args| {
                parse_json(&body_for_json)
            }),
        ),
    ])
}

fn connect_with_timeout(addr_str: &str) -> Result<TcpStream, String> {
    let addrs = addr_str
        .to_socket_addrs()
        .map_err(|e| format!("http: failed to resolve `{addr_str}`: {e}"))?;
    let mut last_err = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, CLIENT_CONNECT_TIMEOUT) {
            Ok(stream) => return Ok(stream),
            Err(e) => last_err = Some(e),
        }
    }
    Err(format!(
        "http: failed to connect to `{addr_str}`: {}",
        last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "no addresses resolved".to_string())
    ))
}

fn perform_curl_request(
    method: &str,
    url: &str,
    body: &[u8],
    headers: &[(String, String)],
) -> Result<RawHttpResponse, String> {
    let mut cmd = Command::new("curl");
    cmd.args(["-sS", "-i", "-L", "--max-redirs"])
        .arg(MAX_REDIRECTS.to_string())
        .arg("--http1.1")
        .arg("-X")
        .arg(method);

    for (k, v) in headers {
        if k.eq_ignore_ascii_case("content-length") || k.eq_ignore_ascii_case("host") {
            continue;
        }
        cmd.arg("-H").arg(format!("{k}: {v}"));
    }

    if !body.is_empty() {
        cmd.args(["--data-binary", "@-"]);
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    cmd.arg(url);

    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            "http: HTTPS requests require `curl` to be installed and available on PATH".to_string()
        } else {
            format!("http: failed to invoke `curl` for HTTPS request: {e}")
        }
    })?;

    if !body.is_empty() {
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(body)
                .map_err(|e| format!("http: failed writing request body to curl: {e}"))?;
        }
    }

    let output = child
        .wait_with_output()
        .map_err(|e| format!("http: failed waiting for curl: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let msg = if stderr.is_empty() {
            format!("curl exited with status {}", output.status)
        } else {
            stderr
        };
        return Err(format!("http: HTTPS request failed: {msg}"));
    }

    // Parse final HTTP header block (curl -i -L emits intermediate 1xx / CONNECT / 3xx blocks).
    let mut slice: &[u8] = &output.stdout;
    loop {
        let Some((head_end, body_start)) = find_double_crlf(slice, 0) else {
            return Err("http: malformed response from curl".to_string());
        };
        let (status, resp_headers) = parse_status_head(&slice[..head_end])?;
        let rest = &slice[body_start..];
        let is_intermediate = (100..=199).contains(&status)
            || matches!(status, 301 | 302 | 303 | 307 | 308)
            || (status == 200 && rest.starts_with(b"HTTP/"));
        if is_intermediate && rest.starts_with(b"HTTP/") {
            slice = rest;
            continue;
        }
        // curl already decodes Transfer-Encoding: chunked when writing stdout.
        return Ok(RawHttpResponse {
            status,
            headers: resp_headers,
            body: rest.to_vec(),
        });
    }
}

fn perform_request(
    method: &str,
    url: &str,
    body: Vec<u8>,
    headers: Vec<(String, String)>,
    redirects_left: usize,
) -> Result<RawHttpResponse, String> {
    let method_upper = method.trim().to_ascii_uppercase();
    if method_upper.is_empty() || method_upper.contains('\r') || method_upper.contains('\n') {
        return Err(format!("http: invalid HTTP method `{method}`"));
    }

    let parsed = parse_url(url)?;
    if parsed.scheme == "https" {
        return perform_curl_request(&method_upper, url, &body, &headers);
    }

    let mut stream = connect_with_timeout(&parsed.connect_addr())?;
    let _ = stream.set_read_timeout(Some(CLIENT_READ_TIMEOUT));
    let _ = stream.set_write_timeout(Some(CLIENT_WRITE_TIMEOUT));

    let mut req_buf = Vec::with_capacity(256 + body.len());
    req_buf.extend_from_slice(format!("{method_upper} {} HTTP/1.1\r\n", parsed.target).as_bytes());

    if !has_header_ci(&headers, "host") {
        req_buf.extend_from_slice(format!("Host: {}\r\n", parsed.host_header()).as_bytes());
    }
    if !has_header_ci(&headers, "user-agent") {
        req_buf.extend_from_slice(b"User-Agent: cook-http/1.0\r\n");
    }
    if !has_header_ci(&headers, "accept") {
        req_buf.extend_from_slice(b"Accept: */*\r\n");
    }
    req_buf.extend_from_slice(b"Connection: close\r\n");

    let needs_content_length =
        !body.is_empty() || matches!(method_upper.as_str(), "POST" | "PUT" | "PATCH");
    if needs_content_length && !has_header_ci(&headers, "content-length") {
        req_buf.extend_from_slice(format!("Content-Length: {}\r\n", body.len()).as_bytes());
    }

    for (k, v) in &headers {
        if k.eq_ignore_ascii_case("connection") {
            continue;
        }
        validate_header_pair(k, v)?;
        req_buf.extend_from_slice(format!("{k}: {v}\r\n").as_bytes());
    }
    req_buf.extend_from_slice(b"\r\n");
    req_buf.extend_from_slice(&body);

    stream
        .write_all(&req_buf)
        .map_err(|e| format!("http: failed writing request: {e}"))?;
    let _ = stream.flush();

    let mut pending = Vec::new();
    let (status, resp_headers, leftover) = loop {
        let Some((head_bytes, leftover)) = read_head(&mut stream, &pending)? else {
            return Err("http: empty response from server".to_string());
        };
        let (st, hdrs) = parse_status_head(&head_bytes)?;
        // Skip informational 1xx responses (e.g., 100 Continue)
        if (100..=199).contains(&st) && st != 101 {
            pending = leftover;
            continue;
        }
        break (st, hdrs, leftover);
    };

    let no_body = method_upper == "HEAD"
        || (100..=199).contains(&status)
        || status == 204
        || status == 304;

    let resp_body = if no_body {
        Vec::new()
    } else if get_header_ci(&resp_headers, "transfer-encoding")
        .map(|te| te.to_ascii_lowercase().contains("chunked"))
        .unwrap_or(false)
    {
        read_chunked_body(&mut stream, &leftover)?
    } else if let Some(cl_str) = get_header_ci(&resp_headers, "content-length") {
        let cl = cl_str
            .trim()
            .parse::<usize>()
            .map_err(|_| format!("http: invalid Content-Length `{cl_str}`"))?;
        read_exact_body(&mut stream, &leftover, cl)?
    } else {
        read_to_eof_body(&mut stream, &leftover)?
    };

    if matches!(status, 301 | 302 | 303 | 307 | 308) {
        if let Some(location) = get_header_ci(&resp_headers, "location") {
            if redirects_left == 0 {
                return Err(format!("http: too many redirects (limit {MAX_REDIRECTS})"));
            }
            let next_url = resolve_redirect(&parsed, location);
            let next_parsed = parse_url(&next_url)?;

            let mut next_headers = headers;
            if !parsed.same_origin(&next_parsed) {
                remove_header_ci(&mut next_headers, "authorization");
            }
            remove_header_ci(&mut next_headers, "host");

            let (next_method, next_body) = if status == 303
                || ((status == 301 || status == 302)
                    && method_upper != "GET"
                    && method_upper != "HEAD")
            {
                remove_header_ci(&mut next_headers, "content-length");
                remove_header_ci(&mut next_headers, "content-type");
                ("GET".to_string(), Vec::new())
            } else {
                (method_upper, body)
            };

            return perform_request(
                &next_method,
                &next_url,
                next_body,
                next_headers,
                redirects_left - 1,
            );
        }
    }

    Ok(RawHttpResponse {
        status,
        headers: resp_headers,
        body: resp_body,
    })
}

struct HttpResponseState {
    status: i64,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    sent: bool,
}

impl HttpResponseState {
    fn new() -> Self {
        Self {
            status: 200,
            headers: Vec::new(),
            body: Vec::new(),
            sent: false,
        }
    }
}

fn build_res_object(state: Rc<RefCell<HttpResponseState>>) -> (Value, Rc<RefCell<Vec<(String, Value)>>>) {
    let res_rc: Rc<RefCell<Vec<(String, Value)>>> = Rc::new(RefCell::new(Vec::new()));
    let weak_for_status = Rc::downgrade(&res_rc);
    let state_for_status = Rc::clone(&state);

    let weak_for_header = Rc::downgrade(&res_rc);
    let state_for_header = Rc::clone(&state);

    let weak_for_send = Rc::downgrade(&res_rc);
    let state_for_send = Rc::clone(&state);

    let weak_for_json = Rc::downgrade(&res_rc);
    let state_for_json = Rc::clone(&state);

    let weak_for_html = Rc::downgrade(&res_rc);
    let state_for_html = Rc::clone(&state);

    let weak_for_redirect = Rc::downgrade(&res_rc);
    let state_for_redirect = Rc::clone(&state);

    let entries = vec![
        (
            "status".to_string(),
            Value::new_native("res.status", move |_vm, args| {
                let code = match args.first() {
                    Some(Value::Int(i)) => *i,
                    Some(other) => {
                        return Err(format!(
                            "res.status: expected int status code, got {}",
                            other.type_name()
                        ))
                    }
                    None => return Err("res.status: missing status code argument".to_string()),
                };
                state_for_status.borrow_mut().status = code;
                Ok(weak_for_status.upgrade().map(Value::Map).unwrap_or(Value::Ghost))
            }),
        ),
        (
            "header".to_string(),
            Value::new_native("res.header", move |_vm, args| {
                let name = match args.first() {
                    Some(Value::Str(s)) => s.clone(),
                    Some(other) => {
                        return Err(format!(
                            "res.header: expected str name, got {}",
                            other.type_name()
                        ))
                    }
                    None => return Err("res.header: missing header name argument".to_string()),
                };
                let val = match args.get(1) {
                    Some(v) => v.display_str(),
                    None => return Err("res.header: missing header value argument".to_string()),
                };
                validate_header_pair(&name, &val)?;
                set_header_ci(&mut state_for_header.borrow_mut().headers, name, val);
                Ok(weak_for_header.upgrade().map(Value::Map).unwrap_or(Value::Ghost))
            }),
        ),
        (
            "send".to_string(),
            Value::new_native("res.send", move |_vm, args| {
                let mut st = state_for_send.borrow_mut();
                match args.first() {
                    None | Some(Value::Ghost) => {
                        st.body.clear();
                    }
                    Some(v @ Value::Map(_)) | Some(v @ Value::List(_)) => {
                        let json = stringify_json(v, false)?;
                        st.body = json.into_bytes();
                        if !has_header_ci(&st.headers, "content-type") {
                            st.headers.push((
                                "Content-Type".to_string(),
                                "application/json; charset=utf-8".to_string(),
                            ));
                        }
                    }
                    Some(v) => {
                        st.body = v.display_str().into_bytes();
                        if !has_header_ci(&st.headers, "content-type") {
                            st.headers.push((
                                "Content-Type".to_string(),
                                "text/plain; charset=utf-8".to_string(),
                            ));
                        }
                    }
                }
                st.sent = true;
                drop(st);
                Ok(weak_for_send.upgrade().map(Value::Map).unwrap_or(Value::Ghost))
            }),
        ),
        (
            "json".to_string(),
            Value::new_native("res.json", move |_vm, args| {
                let val = args.first().unwrap_or(&Value::Ghost);
                let json = stringify_json(val, false)?;
                let mut st = state_for_json.borrow_mut();
                set_header_ci(
                    &mut st.headers,
                    "Content-Type".to_string(),
                    "application/json; charset=utf-8".to_string(),
                );
                st.body = json.into_bytes();
                st.sent = true;
                drop(st);
                Ok(weak_for_json.upgrade().map(Value::Map).unwrap_or(Value::Ghost))
            }),
        ),
        (
            "html".to_string(),
            Value::new_native("res.html", move |_vm, args| {
                let body = args
                    .first()
                    .map(|v| v.display_str())
                    .unwrap_or_default();
                let mut st = state_for_html.borrow_mut();
                set_header_ci(
                    &mut st.headers,
                    "Content-Type".to_string(),
                    "text/html; charset=utf-8".to_string(),
                );
                st.body = body.into_bytes();
                st.sent = true;
                drop(st);
                Ok(weak_for_html.upgrade().map(Value::Map).unwrap_or(Value::Ghost))
            }),
        ),
        (
            "redirect".to_string(),
            Value::new_native("res.redirect", move |_vm, args| {
                let location = match args.first() {
                    Some(Value::Str(s)) => s.clone(),
                    Some(other) => {
                        return Err(format!(
                            "res.redirect: expected str URL, got {}",
                            other.type_name()
                        ))
                    }
                    None => return Err("res.redirect: missing URL argument".to_string()),
                };
                let code = match args.get(1) {
                    None | Some(Value::Ghost) => 302,
                    Some(Value::Int(i)) => *i,
                    Some(other) => {
                        return Err(format!(
                            "res.redirect: expected int status code, got {}",
                            other.type_name()
                        ))
                    }
                };
                validate_header_pair("Location", &location)?;
                let mut st = state_for_redirect.borrow_mut();
                st.status = code;
                set_header_ci(&mut st.headers, "Location".to_string(), location);
                st.body.clear();
                st.sent = true;
                drop(st);
                Ok(weak_for_redirect.upgrade().map(Value::Map).unwrap_or(Value::Ghost))
            }),
        ),
    ];

    *res_rc.borrow_mut() = entries;
    (Value::Map(Rc::clone(&res_rc)), res_rc)
}

fn write_http_response(
    stream: &mut TcpStream,
    status: i64,
    headers: &[(String, String)],
    body: &[u8],
    is_head: bool,
) -> io::Result<()> {
    let mut out = Vec::with_capacity(256 + body.len());
    let reason = status_text(status);
    out.extend_from_slice(format!("HTTP/1.1 {status} {reason}\r\n").as_bytes());

    let mut has_content_type = false;
    for (k, v) in headers {
        if k.eq_ignore_ascii_case("content-length") || k.eq_ignore_ascii_case("connection") {
            continue;
        }
        if k.eq_ignore_ascii_case("content-type") {
            has_content_type = true;
        }
        out.extend_from_slice(format!("{k}: {v}\r\n").as_bytes());
    }
    if !has_content_type {
        out.extend_from_slice(b"Content-Type: text/plain; charset=utf-8\r\n");
    }
    out.extend_from_slice(format!("Content-Length: {}\r\n", body.len()).as_bytes());
    out.extend_from_slice(b"Connection: close\r\n\r\n");
    if !is_head {
        out.extend_from_slice(body);
    }
    stream.write_all(&out)?;
    stream.flush()
}

struct ParsedRequest {
    method: String,
    raw_path: String,
    path: String,
    query: Vec<(String, Value)>,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn parse_server_request(stream: &mut TcpStream) -> Result<Option<ParsedRequest>, String> {
    let Some((head_bytes, leftover)) = read_head(stream, &[])? else {
        return Ok(None);
    };
    let head_str = String::from_utf8_lossy(&head_bytes);
    let mut lines = head_str.split("\r\n");
    let req_line = lines
        .next()
        .ok_or_else(|| "empty request line".to_string())?;
    let mut parts = req_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| "missing HTTP method".to_string())?
        .to_ascii_uppercase();
    let raw_path = parts
        .next()
        .ok_or_else(|| "missing request path".to_string())?
        .to_string();
    let _version = parts
        .next()
        .ok_or_else(|| "missing HTTP version".to_string())?;

    let header_lines: Vec<&str> = lines.collect();
    let headers = parse_headers_lines(&header_lines);

    let body = if get_header_ci(&headers, "transfer-encoding")
        .map(|te| te.to_ascii_lowercase().contains("chunked"))
        .unwrap_or(false)
    {
        read_chunked_body(stream, &leftover)?
    } else if let Some(cl_str) = get_header_ci(&headers, "content-length") {
        let cl = cl_str
            .trim()
            .parse::<usize>()
            .map_err(|_| format!("invalid Content-Length `{cl_str}`"))?;
        read_exact_body(stream, &leftover, cl)?
    } else {
        Vec::new()
    };

    let without_fragment = raw_path
        .split_once('#')
        .map(|(p, _)| p)
        .unwrap_or(&raw_path);
    let (raw_pathname, query_str) = match without_fragment.split_once('?') {
        Some((p, q)) => (p, q),
        None => (without_fragment, ""),
    };
    let path = percent_decode(raw_pathname, false);
    let query = parse_query_string(query_str);

    Ok(Some(ParsedRequest {
        method,
        raw_path,
        path,
        query,
        headers,
        body,
    }))
}

fn serve_loop(vm: &mut VM, args: Vec<Value>) -> Result<Value, String> {
    let port = match args.first() {
        Some(Value::Int(p)) if (0..=65535).contains(p) => *p as u16,
        Some(Value::Int(p)) => {
            return Err(format!("http.serve: port {p} out of range (0..=65535)"))
        }
        Some(other) => {
            return Err(format!(
                "http.serve: expected int port, got {}",
                other.type_name()
            ))
        }
        None => return Err("http.serve: missing port argument".to_string()),
    };

    let handler = match args.get(1) {
        Some(v @ Value::Closure(_))
        | Some(v @ Value::NativeFn(_))
        | Some(v @ Value::BoundMethod { .. })
        | Some(v @ Value::Blueprint(_)) => v.clone(),
        Some(other) => {
            return Err(format!(
                "http.serve: expected handler function, got {}",
                other.type_name()
            ))
        }
        None => return Err("http.serve: missing handler function argument".to_string()),
    };

    let mut host = "0.0.0.0".to_string();
    let mut max_requests: Option<usize> = None;

    if let Some(opts) = args.get(2) {
        match opts {
            Value::Ghost => {}
            Value::Map(m) => {
                let entries = m.borrow();
                if let Some(h) = map_get(&entries, "host") {
                    match h {
                        Value::Str(s) => host = s,
                        Value::Ghost => {}
                        other => {
                            return Err(format!(
                                "http.serve: expected str for opts.host, got {}",
                                other.type_name()
                            ))
                        }
                    }
                }
                if let Some(mr) = map_get(&entries, "max_requests") {
                    match mr {
                        Value::Int(n) if n >= 0 => max_requests = Some(n as usize),
                        Value::Int(n) => {
                            return Err(format!(
                                "http.serve: opts.max_requests must be non-negative, got {n}"
                            ))
                        }
                        Value::Ghost => {}
                        other => {
                            return Err(format!(
                                "http.serve: expected int for opts.max_requests, got {}",
                                other.type_name()
                            ))
                        }
                    }
                }
            }
            other => {
                return Err(format!(
                    "http.serve: expected map for opts, got {}",
                    other.type_name()
                ))
            }
        }
    }

    let bind_addr = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };

    let listener = TcpListener::bind(&bind_addr)
        .map_err(|e| format!("http.serve: failed to bind `{bind_addr}`: {e}"))?;

    if max_requests == Some(0) {
        return Ok(Value::Int(0));
    }

    let mut handled: usize = 0;

    for incoming in listener.incoming() {
        let mut stream = match incoming {
            Ok(s) => s,
            Err(e) => {
                eprintln!("http.serve: accept error: {e}");
                continue;
            }
        };

        let _ = stream.set_read_timeout(Some(SERVER_READ_TIMEOUT));
        let _ = stream.set_write_timeout(Some(SERVER_WRITE_TIMEOUT));

        let parsed_req = match parse_server_request(&mut stream) {
            Ok(Some(r)) => r,
            Ok(None) => continue,
            Err(err) => {
                let _ = write_http_response(
                    &mut stream,
                    400,
                    &[("Content-Type".to_string(), "text/plain; charset=utf-8".to_string())],
                    format!("Bad Request: {err}").as_bytes(),
                    false,
                );
                continue;
            }
        };

        let is_head = parsed_req.method == "HEAD";
        let mut header_entries = Vec::new();
        for (k, v) in parsed_req.headers {
            map_set(&mut header_entries, k, Value::Str(v));
        }

        let body_str = String::from_utf8_lossy(&parsed_req.body).into_owned();
        let body_for_json = body_str.clone();

        let req_val = Value::new_map(vec![
            ("method".to_string(), Value::Str(parsed_req.method)),
            ("path".to_string(), Value::Str(parsed_req.path)),
            ("raw_path".to_string(), Value::Str(parsed_req.raw_path)),
            ("query".to_string(), Value::new_map(parsed_req.query)),
            ("headers".to_string(), Value::new_map(header_entries)),
            ("body".to_string(), Value::Str(body_str)),
            (
                "json".to_string(),
                Value::new_native("req.json", move |_vm, _args| parse_json(&body_for_json)),
            ),
        ]);

        let res_state = Rc::new(RefCell::new(HttpResponseState::new()));
        let (res_val, res_rc) = build_res_object(Rc::clone(&res_state));

        let call_res = vm.call_value(handler.clone(), vec![req_val, res_val]);

        match call_res {
            Ok(ret_val) => {
                let mut st = res_state.borrow_mut();
                if !st.sent {
                    let is_res_self = match &ret_val {
                        Value::Map(m) => Rc::ptr_eq(m, &res_rc),
                        _ => false,
                    };
                    if !is_res_self {
                        match ret_val {
                            Value::Ghost => {}
                            Value::Str(s) => {
                                st.body = s.into_bytes();
                                if !has_header_ci(&st.headers, "content-type") {
                                    st.headers.push((
                                        "Content-Type".to_string(),
                                        "text/plain; charset=utf-8".to_string(),
                                    ));
                                }
                            }
                            v @ Value::Map(_) | v @ Value::List(_) => match stringify_json(&v, false) {
                                Ok(json) => {
                                    st.body = json.into_bytes();
                                    if !has_header_ci(&st.headers, "content-type") {
                                        st.headers.push((
                                            "Content-Type".to_string(),
                                            "application/json; charset=utf-8".to_string(),
                                        ));
                                    }
                                }
                                Err(e) => {
                                    st.status = 500;
                                    st.headers = vec![(
                                        "Content-Type".to_string(),
                                        "text/plain; charset=utf-8".to_string(),
                                    )];
                                    st.body = format!("Internal Server Error: {e}").into_bytes();
                                }
                            },
                            other => {
                                st.body = other.display_str().into_bytes();
                                if !has_header_ci(&st.headers, "content-type") {
                                    st.headers.push((
                                        "Content-Type".to_string(),
                                        "text/plain; charset=utf-8".to_string(),
                                    ));
                                }
                            }
                        }
                    }
                }
                let _ = write_http_response(&mut stream, st.status, &st.headers, &st.body, is_head);
            }
            Err(err_msg) => {
                eprintln!("http.serve: handler error: {err_msg}");
                let st = res_state.borrow();
                if st.sent {
                    let _ = write_http_response(&mut stream, st.status, &st.headers, &st.body, is_head);
                } else {
                    let _ = write_http_response(
                        &mut stream,
                        500,
                        &[("Content-Type".to_string(), "text/plain; charset=utf-8".to_string())],
                        format!("Internal Server Error: {err_msg}").as_bytes(),
                        is_head,
                    );
                }
            }
        }

        handled += 1;
        if let Some(max) = max_requests {
            if handled >= max {
                break;
            }
        }
    }

    Ok(Value::Int(handled as i64))
}

fn expect_url(args: &[Value], fn_name: &str) -> Result<String, String> {
    match args.first() {
        Some(Value::Str(s)) => Ok(s.clone()),
        Some(other) => Err(format!(
            "http.{fn_name}: expected str url, got {}",
            other.type_name()
        )),
        None => Err(format!("http.{fn_name}: missing url argument")),
    }
}

pub fn build_module() -> Value {
    Value::new_module(
        "http",
        vec![
            (
                "get".to_string(),
                Value::new_native("http.get", |_vm, args| {
                    let url = expect_url(&args, "get")?;
                    let headers = extract_headers(args.get(1), "get")?;
                    let resp = perform_request("GET", &url, Vec::new(), headers, MAX_REDIRECTS)?;
                    Ok(build_response_value(resp))
                }),
            ),
            (
                "post".to_string(),
                Value::new_native("http.post", |_vm, args| {
                    let url = expect_url(&args, "post")?;
                    let mut headers = extract_headers(args.get(2), "post")?;
                    let body = encode_body(args.get(1), &mut headers)?;
                    let resp = perform_request("POST", &url, body, headers, MAX_REDIRECTS)?;
                    Ok(build_response_value(resp))
                }),
            ),
            (
                "put".to_string(),
                Value::new_native("http.put", |_vm, args| {
                    let url = expect_url(&args, "put")?;
                    let mut headers = extract_headers(args.get(2), "put")?;
                    let body = encode_body(args.get(1), &mut headers)?;
                    let resp = perform_request("PUT", &url, body, headers, MAX_REDIRECTS)?;
                    Ok(build_response_value(resp))
                }),
            ),
            (
                "delete".to_string(),
                Value::new_native("http.delete", |_vm, args| {
                    let url = expect_url(&args, "delete")?;
                    let headers = extract_headers(args.get(1), "delete")?;
                    let resp = perform_request("DELETE", &url, Vec::new(), headers, MAX_REDIRECTS)?;
                    Ok(build_response_value(resp))
                }),
            ),
            (
                "request".to_string(),
                Value::new_native("http.request", |_vm, args| {
                    let opts = match args.first() {
                        Some(Value::Map(m)) => m.borrow().clone(),
                        Some(other) => {
                            return Err(format!(
                                "http.request: expected opts map, got {}",
                                other.type_name()
                            ))
                        }
                        None => return Err("http.request: missing opts map argument".to_string()),
                    };

                    let method = match map_get(&opts, "method") {
                        Some(Value::Str(s)) => s,
                        None | Some(Value::Ghost) => "GET".to_string(),
                        Some(other) => {
                            return Err(format!(
                                "http.request: expected str for opts.method, got {}",
                                other.type_name()
                            ))
                        }
                    };

                    let url = match map_get(&opts, "url") {
                        Some(Value::Str(s)) => s,
                        Some(other) => {
                            return Err(format!(
                                "http.request: expected str for opts.url, got {}",
                                other.type_name()
                            ))
                        }
                        None => return Err("http.request: missing opts.url".to_string()),
                    };

                    let mut headers = extract_headers(map_get(&opts, "headers").as_ref(), "request")?;
                    let body = encode_body(map_get(&opts, "body").as_ref(), &mut headers)?;

                    let resp = perform_request(&method, &url, body, headers, MAX_REDIRECTS)?;
                    Ok(build_response_value(resp))
                }),
            ),
            (
                "serve".to_string(),
                Value::new_native("http.serve", serve_loop),
            ),
            (
                "status_text".to_string(),
                Value::new_native("http.status_text", |_vm, args| {
                    let code = match args.first() {
                        Some(Value::Int(i)) => *i,
                        Some(other) => {
                            return Err(format!(
                                "http.status_text: expected int code, got {}",
                                other.type_name()
                            ))
                        }
                        None => {
                            return Err("http.status_text: missing status code argument".to_string())
                        }
                    };
                    Ok(Value::Str(status_text(code).to_string()))
                }),
            ),
        ],
    )
}

}

#[cfg(target_arch = "wasm32")]
pub fn build_module() -> crate::value::Value {
    use crate::value::Value;
    let fns = ["get", "post", "put", "delete", "request", "serve"];
    let mut exports: Vec<(String, Value)> = fns
        .into_iter()
        .map(|name| {
            let full = format!("http.{name}");
            (
                name.to_string(),
                Value::new_native(full.clone(), move |_vm, _args| {
                    Err(format!("{full} is disabled in the browser WASM sandbox — use the native cook CLI"))
                }),
            )
        })
        .collect();
    exports.push((
        "status_text".to_string(),
        Value::new_native("http.status_text", |_vm, args| {
            let code = args.first().and_then(|v| match v { Value::Int(i) => Some(*i), _ => None }).unwrap_or(200);
            Ok(Value::Str(status_text(code).to_string()))
        }),
    ));
    Value::new_module("http", exports)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn build_module() -> crate::value::Value {
    native::build_module()
}
