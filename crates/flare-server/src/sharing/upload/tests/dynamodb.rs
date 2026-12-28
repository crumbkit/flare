//! The real DynamoDB stores on a fake table server on loopback, whose
//! transactions follow a script.
//!
//! Shortcut: the fake keeps the items that transactions put and checks only
//! that each is absent. Of the updates it applies the one that sets a
//! share's latest version, without its condition, and ignores the owner's
//! count. A test of other writes needs the DynamoDB stand-in that
//! flare-aws's tests run against.

use flare_aws::{BucketName, EndpointUrl, Endpoints, HostedConfig, Region, Stores, TableName};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What the table does with one request to write.
#[derive(Debug, Clone, Copy)]
pub(super) enum Write {
    /// Applies it and answers.
    Answer,
    /// Applies it and answers a server error, as a lost answer would.
    LoseAnswer,
    /// Writes nothing and answers a server error.
    Fail,
    /// Writes nothing and answers that the service is unavailable.
    Down,
    /// Writes nothing and answers that the table is throttled.
    Throttle,
    /// Writes nothing and answers that another send of the token is still in
    /// progress.
    InProgress,
    /// Writes nothing and closes the connection without an answer.
    Close,
    /// Applies it and closes the connection without an answer.
    CloseAfter,
    /// Applies it and closes the connection in the middle of its answer.
    CutAnswer,
    /// Applies it, sends no answer and keeps the connection open.
    Hang,
}

/// How long the stores wait before they resend a write whose outcome is
/// unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Gap {
    /// The stores' own 6 seconds.
    Store,
    /// An hour, longer than the stores' 20-second deadline. A save that
    /// waited it would be refused, or, when the table applied its first
    /// send, would send only once.
    PastDeadline,
}

/// The fake table server.
#[derive(Clone)]
pub(super) struct Table(Arc<Mutex<State>>);

struct State {
    script: VecDeque<Write>,
    then: Write,
    items: HashMap<(String, String), Value>,
    tokens: HashSet<String>,
    /// The connections that hang.
    open: Vec<TcpStream>,
    /// How many requests to write it received.
    sends: usize,
}

/// What the table sends back on one connection.
enum Reply {
    /// A status and a body.
    Whole(u16, Value),
    /// The head of a success, and then the end of the connection.
    Cut,
    /// The end of the connection.
    Closed,
    /// Nothing, on a connection that stays open.
    Silence,
}

impl Table {
    /// Starts a server whose writes follow `script` and then all do `then`,
    /// and the stores on it, whose resend gap `gap` names.
    pub(super) fn start(script: &[Write], then: Write, gap: Gap) -> (Self, Stores) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let table = Self(Arc::new(Mutex::new(State {
            script: script.iter().copied().collect(),
            then,
            items: HashMap::new(),
            tokens: HashSet::new(),
            open: Vec::new(),
            sends: 0,
        })));
        let served = table.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                served.answer(stream);
            }
        });
        let config = HostedConfig::new(
            Region::try_from("us-east-1").unwrap(),
            TableName::try_from("flare-test").unwrap(),
            BucketName::try_from("flare-test").unwrap(),
        );
        let endpoint = EndpointUrl::try_from(url.as_str()).unwrap();
        let endpoints = Endpoints::new(endpoint.clone(), endpoint);
        let stores = match gap {
            Gap::Store => Stores::connect_at(&config, &endpoints),
            Gap::PastDeadline => {
                Stores::connect_at_with_gap(&config, &endpoints, Duration::from_secs(60 * 60))
            }
        };
        (table, stores)
    }

    /// How many requests to write the table received.
    pub(super) fn sends(&self) -> usize {
        flare_core::lock::recovered(&self.0).sends
    }

    /// How many writes were applied.
    pub(super) fn applied(&self) -> usize {
        flare_core::lock::recovered(&self.0).tokens.len()
    }

    /// Has the next writes follow `script` and then all do `then`.
    pub(super) fn follow(&self, script: &[Write], then: Write) {
        let mut state = flare_core::lock::recovered(&self.0);
        state.script = script.iter().copied().collect();
        state.then = then;
    }

    /// Sets the latest version of every share to `number`, as that many
    /// publishes would.
    pub(super) fn set_latest(&self, number: u32) {
        let mut state = flare_core::lock::recovered(&self.0);
        for item in state.items.values_mut() {
            if item.get("latest").is_some() {
                item["latest"] = json!({ "N": number.to_string() });
            }
        }
    }

    /// Reads one request, answers it and closes the connection, unless the
    /// script says that it hangs.
    fn answer(&self, mut stream: TcpStream) {
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let (mut length, mut call) = (0, String::new());
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap() == 0 {
                return;
            }
            let line = line.trim().to_ascii_lowercase();
            if line.is_empty() {
                break;
            }
            if let Some(value) = line.strip_prefix("content-length:") {
                length = value.trim().parse().unwrap();
            }
            if let Some(value) = line.strip_prefix("x-amz-target:") {
                value
                    .rsplit('.')
                    .next()
                    .unwrap_or_default()
                    .clone_into(&mut call);
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        let request: Value = serde_json::from_slice(&body).unwrap();
        let mut state = flare_core::lock::recovered(&self.0);
        let reply = match call.as_str() {
            "transactwriteitems" => state.write(&request),
            "getitem" => match state.items.get(&key(&request["Key"])) {
                Some(item) => Reply::Whole(200, json!({ "Item": item })),
                None => Reply::Whole(200, json!({})),
            },
            "batchgetitem" => Reply::Whole(200, state.read_many(&request)),
            other => panic!("the fake table has no {other}"),
        };
        let (status, answer, length) = match reply {
            Reply::Whole(status, answer) => {
                let answer = answer.to_string();
                let length = answer.len();
                (status, answer, length)
            }
            Reply::Cut => (200, String::new(), 2),
            Reply::Closed => return,
            Reply::Silence => {
                state.open.push(stream);
                return;
            }
        };
        write!(
            stream,
            "HTTP/1.1 {status} X\r\ncontent-type: application/x-amz-json-1.0\r\n\
             content-length: {length}\r\nconnection: close\r\n\r\n{answer}"
        )
        .unwrap();
    }
}

impl State {
    /// Answers a batch read with every requested item it holds.
    fn read_many(&self, request: &Value) -> Value {
        let mut responses = serde_json::Map::new();
        for (table, asked) in request["RequestItems"].as_object().unwrap() {
            let found: Vec<Value> = asked["Keys"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|wanted| self.items.get(&key(wanted)).cloned())
                .collect();
            responses.insert(table.clone(), Value::Array(found));
        }
        json!({ "Responses": responses, "UnprocessedKeys": {} })
    }

    fn write(&mut self, request: &Value) -> Reply {
        self.sends += 1;
        let next = self.script.pop_front().unwrap_or(self.then);
        let token = request["ClientRequestToken"].as_str().unwrap();
        match next {
            Write::Throttle => return Reply::Whole(400, error("ThrottlingException")),
            Write::InProgress => {
                return Reply::Whole(400, error("TransactionInProgressException"));
            }
            Write::Fail => return Reply::Whole(500, error("InternalServerError")),
            Write::Down => return Reply::Whole(503, error("ServiceUnavailable")),
            Write::Close => return Reply::Closed,
            Write::Answer
            | Write::LoseAnswer
            | Write::CloseAfter
            | Write::CutAnswer
            | Write::Hang => {}
        }
        if !self.tokens.contains(token) {
            let items = request["TransactItems"].as_array().unwrap();
            let puts = || items.iter().map(|item| &item["Put"]["Item"]);
            let taken = |item: &Value| !item.is_null() && self.items.contains_key(&key(item));
            if puts().any(taken) {
                let reasons: Vec<Value> = puts()
                    .map(|item| {
                        if taken(item) {
                            "ConditionalCheckFailed"
                        } else {
                            "None"
                        }
                    })
                    .map(|code| json!({ "Code": code }))
                    .collect();
                let mut cancelled = error("TransactionCanceledException");
                cancelled["CancellationReasons"] = json!(reasons);
                return Reply::Whole(400, cancelled);
            }
            for item in puts().filter(|item| !item.is_null()) {
                self.items.insert(key(item), item.clone());
            }
            for update in items.iter().map(|item| &item["Update"]) {
                let next = &update["ExpressionAttributeValues"][":next"];
                if !next.is_null()
                    && let Some(item) = self.items.get_mut(&key(&update["Key"]))
                {
                    item["latest"] = next.clone();
                }
            }
            self.tokens.insert(token.to_owned());
        }
        match next {
            Write::LoseAnswer => Reply::Whole(500, error("InternalServerError")),
            Write::CloseAfter => Reply::Closed,
            Write::CutAnswer => Reply::Cut,
            Write::Hang => Reply::Silence,
            _ => Reply::Whole(200, json!({})),
        }
    }
}

/// The table's key of `item`.
fn key(item: &Value) -> (String, String) {
    let part = |name: &str| item[name]["S"].as_str().unwrap().to_owned();
    (part("pk"), part("sk"))
}

fn error(name: &str) -> Value {
    json!({ "__type": format!("com.amazonaws.dynamodb.v20120810#{name}"), "message": "x" })
}
