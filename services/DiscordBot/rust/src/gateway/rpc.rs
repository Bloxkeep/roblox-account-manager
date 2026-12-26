// The object's fetch: the worker's calls (the JavaScript bot's RPC methods, one path each, their arguments a JSON list),
// and the apps' sockets (/remote/connect, /feeds/connect) passed on as they came.
use super::G;
use crate::js::{self, R};
use serde_json::Value;
use std::rc::Rc;
use worker::{Request, Response};

impl G {
    pub async fn fetch(self: Rc<Self>, mut req: Request) -> R<Response> {
        let path = req.url()?.path().to_string();
        if path == "/feeds/connect" || path == "/remote/connect" {
            return self.connect_socket(&req).await;
        }
        let args = js::object_args(&mut req).await?;
        let a = |n: usize| args.get(n).cloned().unwrap_or(Value::Null);
        let out: R<Value> = match path.trim_start_matches('/') {
            "status" => self.status().await,
            "invite" => self.invite().await.map(Value::String),
            "beat" => self.beat(&a(0)).await,
            "downloads" => self.downloads().await,
            "communityShown" => Ok(self.community_shown()),
            "latest" => self.latest().await,
            "weao" => self.weao().await,
            "priceImage" => self.price_image(&a(0)).await.map(Value::Bool),
            "wikiGame" => self.wiki_game(&js::string(&a(0))).await,
            "wikiIndex" => self.wiki_index().await,
            "onlineNow" => self.online_now((js::number(&a(0)) as usize).max(1)),
            "feedRaw" => self.feed_raw(&js::string(&a(0))).map(Value::Array),
            "startSetup" => {
                self.start_setup(&a(0));
                Ok(Value::Null)
            }
            "interaction" => self.interaction(&a(0)).await,
            "noteInteraction" => {
                self.note_interaction(&a(0), &a(1), &a(2));
                Ok(Value::Null)
            }
            "pcChoices" => self.pc_choices(&a(0)),
            "component" => self.component(&a(0)).await,
            "ensure" => self.clone().ensure(&a(0)).await.map(|_| Value::Null),
            "retire" => self.retire().await,
            _ => return Ok(Response::ok("not found")?.with_status(404)),
        };
        js::object_reply(out)
    }
}
