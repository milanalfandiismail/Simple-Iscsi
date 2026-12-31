use super::*;

pub(super) struct RequestData<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub query_params: HashMap<&'a str, &'a str>,
    pub body: String,
}

pub(super) fn parse_request(req: &str) -> Result<RequestData<'_>, String> {
    let mut lines = req.lines();
    let request_line = match lines.next() {
        Some(l) => l,
        None => return Err(build_response(400, "Bad Request", "text/plain", "Invalid Request")),
    };

    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return Err(build_response(400, "Bad Request", "text/plain", "Invalid Request Line"));
    }

    let method = parts[0];
    let path_and_query = parts[1];

    // Handle OPTIONS for CORS preflight
    if method == "OPTIONS" {
        return Err(format!(
            "HTTP/1.1 204 No Content\r\n\
             Access-Control-Allow-Origin: *\r\n\
             Access-Control-Allow-Methods: GET, POST, PUT, DELETE, OPTIONS\r\n\
             Access-Control-Allow-Headers: Content-Type, Authorization, X-Requested-With, *\r\n\
             Access-Control-Max-Age: 86400\r\n\
             Connection: close\r\n\r\n"
        ));
    }

    // Split path and query parameters
    let path_parts: Vec<&str> = path_and_query.split('?').collect();
    let path = path_parts[0];
    let query_str = path_parts.get(1).cloned().unwrap_or("");

    // Parse query params simple helper
    let mut query_params = HashMap::new();
    for pair in query_str.split('&') {
        let kv: Vec<&str> = pair.split('=').collect();
        if kv.len() == 2 {
            query_params.insert(kv[0], kv[1]);
        }
    }

    // Extract POST body
    let mut body = String::new();
    if method == "POST" {
        let req_str = req.to_string();
        if let Some(pos) = req_str.find("\r\n\r\n") {
            body = req_str[pos + 4..].to_string();
        }
    }
    Ok(RequestData {
        method,
        path,
        query_params,
        body,
    })
}
