//! One geometry function for the native-resolution overlay and pointer targets.
use super::{Data, Overlay, plain, rect};
use crate::client_window::smart_terminal::{Key, Layout, Page, Tab};
const ICE: [u8; 3] = [198, 254, 217];
const GREEN: [u8; 3] = [69, 242, 131];
const LOW: [u8; 3] = [112, 178, 143];
const GOLD: [u8; 3] = [255, 192, 96];
const INK: [u8; 3] = [4, 28, 21];
fn money(n: i64) -> String {
    format!("$\u{20}{n}")
}
fn compact(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_owned();
    }
    let mut s = s.chars().take(n.saturating_sub(2)).collect::<String>();
    s.push_str("..");
    s
}
impl Overlay {
    fn draw_preview(&mut self,px:&mut [u8],w:usize,h:usize,region:[usize;4],p:&Page,sz:u16){
        let [l,t,r,b]=region;if b<=t+sz as usize*3||r<=l+4{return}
        rect(px,w,h,l,t,r,b,[8,23,26,255]);
        let step=(sz as usize).max(10);let label_h=step+step/3;
        let shadow=[13,41,43,255];let bottom=b-label_h;
        rect(px,w,h,l,t,r,t+2,[41,113,103,255]);rect(px,w,h,l,bottom,r,bottom+1,[38,91,84,255]);
        for x in (l+step..r).step_by(step){rect(px,w,h,x,t+2,x+1,bottom,shadow);}
        for y in (t+step..bottom).step_by(step){rect(px,w,h,l,y,r,y+1,shadow);}
        let loaded=self.catalogue.blit(p.preview_ref.as_deref(),px,w,h,[l+step/2,t+3,r-step/2,bottom-3]);
        let text=match(loaded,p.ru){(true,true)=>"3D / МОДЕЛЬ ПРЕДМЕТА",(true,false)=>"3D / ITEM MODEL",(false,true)=>"НЕТ ЛОКАЛЬНОЙ МОДЕЛИ",(false,false)=>"NO LOCAL MODEL"};
        self.text(px,w,h,l+step/3,bottom,text,sz.saturating_sub(3),if loaded{ICE}else{LOW},r-step/3);
    }
    pub(super) fn draw_desk(&mut self, px: &mut [u8], w: usize, h: usize, p: &Page, data: &Data) {
        let Layout {
            x: l,
            end: r,
            y: t,
            bottom: b,
            step: d,
            first,
            body,
            count,
            split,
            input,
            size: sz,
        } = Layout::new(w, h);
        if w < 240 || h < 156 {
            return;
        }
        let lang = |a: &'static str, e: &'static str| if p.ru { a } else { e };
        let small = sz.saturating_sub(2).max(9);
        let pad = d / 2;
        let cell = (self.font.metrics('M', sz as f32).advance_width.ceil() as usize).max(1);
        let columns = |a: usize, z: usize| z.saturating_sub(a) / cell;
        let x = l + pad;
        let right = split + pad;
        let edge = r.saturating_sub(pad);
        let mut rule = |a: usize, y: usize, z: usize, bot: usize, color: [u8; 4]| {
            rect(px, w, h, a, y, z, bot, color)
        };
        rule(l, t, r, b, [2, 14, 12, 249]);
        rule(l, t, r, t + 2, [73, 225, 121, 255]);
        rule(l, t + d, r, first, [9, 40, 29, 255]);
        rule(l, input, r, input + d, [9, 40, 29, 255]);
        if p.focus {
            rule(l, input, l + 3, input + d, [69, 243, 131, 255])
        }
        let title = if p.bridge { "LR / CORECLR" } else { "LR / NAV" };
        macro_rules! label {
            ($xx:expr,$y:expr,$s:expr,$sz:expr,$c:expr,$max:expr) => {
                self.text(
                    px,
                    w,
                    h,
                    $xx,
                    $y + (d.saturating_sub(usize::from($sz))) / 3,
                    $s,
                    $sz,
                    $c,
                    $max,
                )
            };
        }
        label!(x, t, title, sz, GREEN, l + (r - l) / 3);
        let stat = if p.pending {
            lang("ЖДЁТ ОТВЕТА", "AWAITING REPLY").to_owned()
        } else {
            format!("{}  {:02}/12", lang("К ВЫДАЧЕ", "IN QUEUE"), p.queued)
        };
        label!(
            l + (r - l) / 3,
            t,
            &stat,
            small,
            if p.pending { GOLD } else { LOW },
            r.saturating_sub(8 * d)
        );
        label!(
            r.saturating_sub(8 * d),
            t,
            &money(data.credits.into()),
            sz,
            ICE,
            r.saturating_sub(3 * d)
        );
        label!(
            r.saturating_sub(d * 3),
            t,
            lang("RU F7", "EN F7"),
            small,
            LOW,
            edge
        );
        if p.ready {
            for (i, tab) in Tab::ALL.into_iter().enumerate() {
                let a = l + i * (r - l) / 6;
                let z = l + (i + 1) * (r - l) / 6;
                let active = tab == p.tab;
                if active {
                    rect(px, w, h, a, t + d, z, first, [75, 236, 139, 255])
                }
                let title = if (z - a) > cell * 14 {
                    format!("F{} {}", i + 1, tab.title(p.ru))
                } else {
                    tab.title(p.ru).into()
                };
                label!(
                    a + pad,
                    t + d + d / 7,
                    &title,
                    small,
                    if active { INK } else { ICE },
                    z - 3
                );
            }
        } else {
            label!(
                x,
                t + d + d / 7,
                lang(
                    "ПЕРВЫЙ ЗАПУСК    /    ENTER  ПРОДОЛЖИТЬ",
                    "FIRST USE    /    ENTER  CONTINUE"
                ),
                small,
                ICE,
                edge
            );
        }
        let note_y = input.saturating_sub(d);
        if p.tab == Tab::Console {
            let stripped = if let Some(reply) = &p.reply {
                reply.to_string()
            } else {
                plain(&data.text)
            };
            let cols = columns(x, edge).max(1);
            let mut lines = Vec::new();
            for line in stripped.lines() {
                if line.is_empty() {
                    lines.push(String::new());
                    continue;
                }
                let v: Vec<_> = line.chars().collect();
                lines.extend(v.chunks(cols).map(|c| c.iter().collect::<String>()));
            }
            let step = usize::from(sz) + 4;
            let cap = note_y.saturating_sub(first + pad) / step;
            let at = (data.scroll.max(0) as usize).min(lines.len().saturating_sub(cap));
            for (n, s) in lines.iter().skip(at).take(cap).enumerate() {
                self.text(px, w, h, x, first + pad + n * step, s, sz, GREEN, edge)
            }
        } else {
            let end = split.saturating_sub(pad);
            let badge = end.saturating_sub(cell * 10);
            let price = badge.saturating_sub(cell * 7);
            let title = match p.tab {
                Tab::Moons => lang("НАПРАВЛЕНИЕ", "DESTINATION"),
                Tab::Radar => lang("КОД УСТРОЙСТВА", "ACCESS CODE"),
                Tab::Files => lang("УКАЗАТЕЛЬ", "FILE INDEX"),
                Tab::Items => lang("РЕЕСТР", "MANIFEST"),
                _ => lang("СНАРЯЖЕНИЕ", "EQUIPMENT"),
            };
            label!(
                x,
                first,
                &format!(
                    "{}  {:02}/{:02}",
                    title,
                    (p.selected + 1).min(p.rows.len()),
                    p.rows.len()
                ),
                small,
                LOW,
                price
            );
            if matches!(p.tab, Tab::Store | Tab::Moons) {
                label!(price, first, lang("ЦЕНА", "COST"), small, LOW, badge);
            }
            let heading = match p.tab {
                Tab::Store => lang("В ЗАКАЗЕ", "IN CART"),
                Tab::Items => lang("ВЕС", "MASS"),
                Tab::Files => lang("ФАЙЛ", "FILE"),
                _ => lang("СТАТУС", "STATUS"),
            };
            label!(badge, first, heading, small, LOW, end);
            rect(
                px,
                w,
                h,
                split,
                first + d / 4,
                split + 1,
                note_y,
                [25, 73, 52, 255],
            );
            let begin = p.visible_start(count);
            for (i, row) in p.rows.iter().enumerate().skip(begin).take(count) {
                let y = body + (i - begin) * d;
                let sel = i == p.selected;
                let mark = p.cart.marked.contains_key(&row.key);
                if sel {
                    rect(px, w, h, l + 3, y, split - 4, y + d - 1, [17, 78, 53, 255]);
                    rect(px, w, h, l + 3, y, l + 6, y + d - 1, [72, 247, 134, 255]);
                } else if i % 2 == 0 {
                    rect(px, w, h, l + 3, y, split - 4, y + d - 1, [6, 26, 20, 255]);
                }
                let c = if sel {
                    ICE
                } else if row.available {
                    GREEN
                } else {
                    LOW
                };
                label!(
                    x,
                    y,
                    if sel {
                        ">"
                    } else if mark {
                        "+"
                    } else {
                        ""
                    },
                    sz,
                    GREEN,
                    x + 2 * cell
                );
                let start = x + 2 * cell;
                let cap = if row.price.is_some() { price } else { badge };
                label!(
                    start,
                    y,
                    &compact(&row.name, columns(start, cap).saturating_sub(1)),
                    sz,
                    c,
                    cap
                );
                if let Some(cost) = row.price {
                    label!(price, y, &format!("$ {cost}"), sz, c, badge);
                }
                let status = match p.tab {
                    Tab::Store if mark => format!("[x]  {:02}", p.cart.quantity(&row.key)),
                    Tab::Store => format!("[ ]  {:02}", p.cart.quantity(&row.key)),
                    Tab::Moons if row.available => lang("ГОТОВО", "READY").into(),
                    Tab::Moons if matches!(row.key, Key::Extension { .. }) => "MOD".into(),
                    Tab::Moons => lang("ЗАКРЫТО", "LOCKED").into(),
                    _ => row.right.clone(),
                };
                let c = if !row.available && mark {
                    GOLD
                } else if mark {
                    GREEN
                } else {
                    c
                };
                label!(badge, y, &status, small, c, end);
            }
            if p.rows.len() > count {
                let len = d * count;
                let start = body + len * begin / p.rows.len();
                let stop = (start + (len * count / p.rows.len()).max(3)).min(body + len);
                rect(
                    px,
                    w,
                    h,
                    split - 4,
                    start,
                    split - 1,
                    stop,
                    [70, 202, 133, 255],
                );
            }
            let summary = if p.tab == Tab::Store {
                lang("КОРЗИНА", "ORDER")
            } else {
                lang("ВЫБРАНО", "SELECTED")
            };
            label!(right, first, summary, small, LOW, edge);
            if let Some(row) = p.rows.get(p.selected) {
                label!(
                    right,
                    body,
                    &compact(&row.name, columns(right, edge)),
                    sz,
                    ICE,
                    edge
                );
                label!(
                    right,
                    body + d,
                    &compact(&row.detail, columns(right, edge) + 2),
                    small,
                    if row.available { GREEN } else { GOLD },
                    edge
                );
                let y = body + 2 * d;
                if p.tab == Tab::Store {
                    let q = (r - split) / 4;
                    for (a, z, title) in [
                        (split + 3, split + q, "  -"),
                        (
                            split + q + 2,
                            r - q - 2,
                            if p.cart.marked.contains_key(&row.key) {
                                lang("УБРАТЬ", "REMOVE")
                            } else {
                                lang("ДОБАВИТЬ", "ADD")
                            },
                        ),
                        (r - q, r - 2, "  +"),
                    ] {
                        rect(px, w, h, a, y, z, y + d - 1, [20, 76, 55, 255]);
                        label!(a + pad, y, title, small, ICE, z);
                    }
                    let pay_y = input.saturating_sub(2 * d);
                    let top=body+3*d;let end_preview=top+(pay_y.saturating_sub(top+2*d))*68/100;
                    self.draw_preview(px,w,h,[right,top,edge,end_preview],p,small);
                    let cart_y=end_preview+d/3;
                    let lines = pay_y.saturating_sub(d+cart_y)/d;
                    for (n, ln) in p.cart.marked.values().take(lines).enumerate() {
                        let y = cart_y+n*d;
                        label!(
                            right,
                            y,
                            &compact(
                                &format!("{}x {}", ln.qty, ln.name),
                                columns(right, edge.saturating_sub(7 * cell))
                            ),
                            small,
                            ICE,
                            edge.saturating_sub(7 * cell)
                        );
                        label!(
                            edge.saturating_sub(7 * cell),
                            y,
                            &format!("$ {}", i64::from(ln.price) * i64::from(ln.qty)),
                            small,
                            ICE,
                            edge
                        );
                    }
                    let cost = p.cart.total();
                    let count = p.cart.units();
                    let c = if cost > data.credits.into() || count as usize + p.queued > 12 {
                        GOLD
                    } else {
                        GREEN
                    };
                    if pay_y >= body + 4 * d {
                        label!(
                            right,
                            pay_y - d,
                            &format!("{}  {count}   /   $ {cost}", lang("ИТОГО", "TOTAL")),
                            sz,
                            c,
                            edge
                        );
                    }
                    rect(
                        px,
                        w,
                        h,
                        split + pad,
                        pay_y,
                        edge,
                        pay_y + d - 1,
                        [22, 81, 57, 255],
                    );
                    label!(
                        right + pad,
                        pay_y,
                        lang("ENTER  ОФОРМИТЬ", "ENTER  CHECK OUT"),
                        small,
                        ICE,
                        edge
                    );
                } else {
                    let hint = match p.tab {
                        Tab::Moons => lang("SPACE  ВЫБРАТЬ КУРС", "SPACE  SET COURSE"),
                        Tab::Radar => lang("SPACE  ОТПРАВИТЬ КОД", "SPACE  SEND CODE"),
                        Tab::Files => lang("Справочный индекс", "File index only"),
                        _ => lang("Данные из реестра", "Manifest data"),
                    };
                    label!(
                        right,
                        y,
                        hint,
                        small,
                        if row.available { GREEN } else { LOW },
                        edge
                    );
                    if p.tab == Tab::Items {self.draw_preview(px,w,h,[right,y+d,edge,note_y-d],p,small);}
                    if p.tab == Tab::Radar {
                        label!(
                            right,
                            y + d * 2,
                            lang("Нет связи с объектами", "No devices linked"),
                            small,
                            GOLD,
                            edge
                        );
                    }
                }
            }
        }
        if !data.notice.is_empty() {
            label!(x, note_y, &data.notice, small, GOLD, edge);
        }
        let mut tail = data
            .input
            .chars()
            .rev()
            .take(columns(x, r.saturating_sub(d * 6)).saturating_sub(4))
            .collect::<Vec<_>>();
        tail.reverse();
        let prompt = if !p.focus && data.input.is_empty() {
            lang("> Введите команду... ", "> Type a command... ").to_owned()
        } else {
            format!("> {}_", tail.into_iter().collect::<String>())
        };
        label!(
            x,
            input,
            &prompt,
            sz,
            if p.focus { ICE } else { LOW },
            r.saturating_sub(5 * d)
        );
        label!(
            r.saturating_sub(5 * d),
            input,
            lang("ВВОД  >", "SEND  >"),
            small,
            GREEN,
            edge
        );
        let help = if p.focus || p.tab == Tab::Console {
            lang(
                "ENTER  ВВОД   |   UP/DN  ИСТОРИЯ   |   PGUP/DN  ТЕКСТ   |   ESC  ВЫХОД",
                "ENTER  SEND   |   UP/DN  HISTORY   |   PGUP/DN  SCROLL   |   ESC  EXIT",
            )
        } else if p.tab == Tab::Store {
            lang(
                "TAB  ВКЛАДКИ   UP/DN  ВЫБОР   +/-  КОЛ-ВО   SPACE  В КОРЗИНУ   DEL  ОЧИСТИТЬ   F9  ПОВТОР",
                "TAB  PAGES   UP/DN  SELECT   +/-  QTY   SPACE  TOGGLE   DEL  CLEAR   F9  REORDER   ESC  EXIT",
            )
        } else {
            lang(
                "TAB  ВКЛАДКИ    UP/DN  ВЫБОР    SPACE  ДЕЙСТВИЕ    F7  ЯЗЫК    ESC  ВЫХОД",
                "TAB  PAGES    UP/DN  SELECT    SPACE  ACTION    F7  LANGUAGE    ESC  EXIT",
            )
        };
        label!(x, b - d, help, small, LOW, edge);
    }
}
