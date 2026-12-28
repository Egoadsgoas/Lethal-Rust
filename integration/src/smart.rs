//! Read-only offers from the loaded terminal graph and the active price table.
use super::*;
use lre_original_runtime::terminal::discounted_price;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SmartRow {
    pub id: i32,
    pub name: String,
    /// A negative price is an unavailable quote, never an amount payable.
    pub price: i32,
    pub available: bool,
    pub detail: String,
}

#[derive(Default)]
pub(super) struct Links {
    items: BTreeMap<i32, String>,
    routes: BTreeMap<i32, (String, i32)>,
}

impl Game {
    // An item ID here is a store slot. A destination ID is its ordered level
    // index. Neither localized names nor metadata IDs provide that identity.
    fn links(&self) -> &Links {
        self.smart_links.get_or_init(|| {
            let mut links = Links::default();
            let active = &self.cat.ordered[..self.cat.active_len];
            for verb in active
                .iter()
                .filter(|v| v.verb && matches!(v.word.as_str(), "buy" | "route"))
            {
                for (noun, prompt_id) in &verb.nouns {
                    let Some(key) = active.iter().find(|k| k.id == *noun) else {
                        continue;
                    };
                    let command = format!("{} {}", verb.word, key.word);
                    let parsed = self.cat.parse(&Case {
                        input: command.clone(),
                        server: true,
                        ..Default::default()
                    });
                    if parsed.node.as_ref() != Some(prompt_id) || !parsed.effects.is_empty() {
                        continue;
                    }
                    let confirmed = self.cat.parse(&Case {
                        input: "confirm".into(),
                        current: Some(prompt_id.clone()),
                        server: true,
                        ..Default::default()
                    });
                    let Some(result_id) = confirmed.node else {
                        continue;
                    };
                    let prompt = &self.nodes[prompt_id]["fields"];
                    let result = &self.nodes[&result_id]["fields"];
                    if verb.word == "route" {
                        let (Ok(id), Ok(price)) =
                            (num(result, "buyRerouteToMoon"), num(result, "itemCost"))
                        else {
                            continue;
                        };
                        if id >= 0 && price >= 0 && prompt["itemCost"] == price {
                            links.routes.entry(id).or_insert((command, price));
                        }
                    } else if let Ok(slot) = num(result, "buyItemIndex") {
                        if slot >= 0 && prompt["buyItemIndex"] == slot {
                            links.items.entry(slot).or_insert(command);
                        }
                    }
                }
            }
            links
        })
    }
}

impl Session {
    pub fn terminal_pending(&self) -> bool {
        self.current
            .as_ref()
            .is_some_and(|id| self.game.cat.nodes.get(id).is_some_and(|n| n.overrides))
    }

    pub fn terminal_unknown(&self, input: &str) -> bool {
        self.game.cat.unknown_command(&Case {
            input: input.to_owned(),
            current: self.current.clone(),
            amount: self.amount,
            server: true,
            ..Default::default()
        })
    }

    pub fn item_offers(&self) -> Vec<SmartRow> {
        let links = self.game.links();
        self.game
            .store
            .iter()
            .enumerate()
            .map(|(slot, key)| {
                let fields = &self.game.items[key]["fields"];
                let id = slot as i32;
                let sale = self.sale_percent(slot);
                let price = sale
                    .as_ref()
                    .ok()
                    .and_then(|&percent| {
                        let worth = num(fields, "creditsWorth").ok()?;
                        (worth >= 0).then(|| discounted_price(worth, percent, 1))
                    })
                    .unwrap_or(-1);
                let available = price >= 0 && links.items.contains_key(&id);
                let detail = match sale {
                    _ if price < 0 => "Price unavailable".into(),
                    _ if !available => "No purchase command".into(),
                    Ok(percent) if percent < 100 => format!("{}% off", 100 - percent),
                    _ => String::new(),
                };
                SmartRow {
                    id,
                    name: fields["itemName"].as_str().unwrap_or_default().to_owned(),
                    price,
                    available,
                    detail,
                }
            })
            .collect()
    }

    pub fn route_offers(&self) -> Vec<SmartRow> {
        let links = self.game.links();
        self.game
            .ordered_levels
            .iter()
            .flatten()
            .enumerate()
            .filter_map(|(index, key)| {
                let id = i32::try_from(index).ok()?;
                let name = txt(&self.game.levels[key]["fields"], "PlanetName")
                    .ok()?
                    .to_owned();
                let price = links.routes.get(&id).map_or(-1, |(_, price)| *price);
                let detail = if price < 0 {
                    "No route command"
                } else if id == self.ship.current_level {
                    "Current orbit"
                } else {
                    ""
                };
                Some(SmartRow {
                    id,
                    name,
                    price,
                    available: detail.is_empty(),
                    detail: detail.into(),
                })
            })
            .collect()
    }

    pub fn item_command(&self, slot: i32) -> F<&str> {
        self.game
            .links()
            .items
            .get(&slot)
            .map(String::as_str)
            .ok_or_else(|| "Unknown store slot".into())
    }

    pub fn route_command(&self, index: i32) -> F<&str> {
        self.game
            .links()
            .routes
            .get(&index)
            .map(|pair| pair.0.as_str())
            .ok_or_else(|| "Unknown route".into())
    }
}
