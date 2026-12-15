use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileTrack {
    pub set_id: i64,
    pub map_id: Option<i64>,
    pub artist: String,
    pub title: String,
    pub mapper: String,
    pub count: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OsuProfile {
    pub id: i64,
    pub username: String,
    pub avatar: String,
    pub banner: Option<String>,
    pub favorites: Vec<ProfileTrack>,
    pub played: Vec<ProfileTrack>,
}

fn clean_user_key(input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    let stripped = if let Some(idx) = trimmed.find("/users/") {
        &trimmed[idx + 7..]
    } else if let Some(idx) = trimmed.find("/u/") {
        &trimmed[idx + 3..]
    } else {
        trimmed
    };
    let key = stripped.split(['/', '?', '#']).next().unwrap_or("").trim();
    if key.is_empty() || key.len() > 64 {
        return Err("Invalid username or ID".into());
    }
    Ok(key.to_string())
}

fn decode_entities(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&apos;", "'")
        .replace("&#039;", "'")
}

fn parse_user_from_html(html: &str) -> Result<(i64, String, String, Option<String>), String> {
    for part in html.split("data-initial-data=\"") {
        if let Some(end) = part.find('"') {
            let raw = decode_entities(&part[..end]);
            if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                if let Some(u) = v.get("user") {
                    let id = u.get("id").and_then(|x| x.as_i64()).unwrap_or(0);
                    let username = u.get("username").and_then(|x| x.as_str()).unwrap_or("");
                    if id > 0 && !username.is_empty() {
                        let av = u
                            .get("avatar_url")
                            .and_then(|x| x.as_str())
                            .filter(|s| s.starts_with("https://a.ppy.sh/"))
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| format!("https://a.ppy.sh/{}", id));
                        let banner = u
                            .get("cover_url")
                            .and_then(|x| x.as_str())
                            .filter(|s| s.starts_with("https://assets.ppy.sh/"))
                            .map(|s| s.to_string());
                        return Ok((id, username.to_string(), av, banner));
                    }
                }
            }
        }
    }
    Err("Profile not found".into())
}

fn simplify(items: &[Value], ranked: bool) -> Vec<ProfileTrack> {
    let mut map: HashMap<i64, ProfileTrack> = HashMap::new();
    let mut order: Vec<i64> = Vec::new();
    for rec in items {
        let t = if ranked {
            rec.get("beatmapset").unwrap_or(&Value::Null)
        } else {
            rec
        };
        let id = t.get("id").and_then(|x| x.as_i64()).unwrap_or(0);
        let title = t.get("title").and_then(|x| x.as_str()).unwrap_or("");
        if id <= 0 || title.is_empty() {
            continue;
        }
        if !map.contains_key(&id) {
            order.push(id);
            map.insert(
                id,
                ProfileTrack {
                    set_id: id,
                    map_id: if ranked {
                        rec.get("beatmap_id").and_then(|x| x.as_i64())
                    } else {
                        None
                    },
                    artist: t.get("artist").and_then(|x| x.as_str()).unwrap_or("").into(),
                    title: title.into(),
                    mapper: t.get("creator").and_then(|x| x.as_str()).unwrap_or("").into(),
                    count: if ranked { Some(0) } else { None },
                },
            );
        }
        if ranked {
            if let Some(entry) = map.get_mut(&id) {
                let add = rec.get("count").and_then(|x| x.as_i64()).unwrap_or(0);
                entry.count = Some(entry.count.unwrap_or(0) + add);
            }
        }
    }
    let mut rows: Vec<ProfileTrack> = order.into_iter().filter_map(|id| map.remove(&id)).collect();
    if ranked {
        rows.sort_by(|a, b| b.count.unwrap_or(0).cmp(&a.count.unwrap_or(0)));
    }
    rows
}

pub async fn connect_profile(input: &str) -> Result<OsuProfile, String> {
    let key = clean_user_key(input)?;
    let client = reqwest::Client::builder()
        .user_agent("o!mtrl/1.2 (https://github.com/tohrumeow/osu-wave)")
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;

    let page_url = format!("https://osu.ppy.sh/users/{}", key);
    let html = client
        .get(&page_url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .text()
        .await
        .map_err(|e| e.to_string())?;

    let (id, username, avatar, banner) = parse_user_from_html(&html)?;

    let fav_url = format!("https://osu.ppy.sh/users/{}/beatmapsets/favourite?limit=100&offset=0", id);
    let play_url = format!("https://osu.ppy.sh/users/{}/beatmapsets/most_played?limit=100&offset=0", id);

    let (fav_res, play_res) = tokio::join!(client.get(&fav_url).send(), client.get(&play_url).send());

    let fav_json: Vec<Value> = match fav_res {
        Ok(r) => r.json().await.unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    let play_json: Vec<Value> = match play_res {
        Ok(r) => r.json().await.unwrap_or_default(),
        Err(_) => Vec::new(),
    };

    Ok(OsuProfile {
        id,
        username,
        avatar,
        banner,
        favorites: simplify(&fav_json, false),
        played: simplify(&play_json, true),
    })
}
