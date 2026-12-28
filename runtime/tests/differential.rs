use lre_original_runtime::{quota::*, terminal::*};
use std::io::{BufRead, BufReader};

fn cfg(h: f32, n: i32, s: f32, days: i32) -> Settings {
    Settings {
        hour_length: h,
        hours_per_day: n,
        global_speed: s,
        starting_quota: 130,
        starting_credits: 60,
        initial_days: days,
        steepness: 16.0,
        base_increase: 100.,
        randomizer_multiplier: 1.0,
    }
}
fn q(left: f32) -> Quota {
    Quota {
        fulfilled_count: 0,
        target: 0,
        sold: 0,
        credits: 0,
        time_left: left,
        days_left: 0,
        hours_left: 0,
        buying_rate: 0.0,
    }
}

#[test]
#[ignore = "uses the pinned original managed assembly via oracle; run verify.ps1"]
fn isolated_original_il_differential() {
    let input = std::env::var_os("LRE_ORACLE_VECTORS").expect("verify.ps1 produces this file");
    let file = std::fs::File::open(input).unwrap();
    let mut counts = [0usize; 5];
    for (row, line) in BufReader::new(file).lines().enumerate() {
        let line = line.unwrap();
        let col: Vec<_> = line.split(',').collect();
        let i = |n: usize| col[n].parse::<i32>().unwrap();
        let f = |n: usize| col[n].parse::<f32>().unwrap();
        let b = |n: usize| i(n) != 0;
        let exact = |actual: f32, n: usize| {
            assert_eq!(
                actual.to_bits(),
                f(n).to_bits(),
                "row {} column {}; {actual} vs {}; {line}",
                row + 1,
                n,
                f(n)
            )
        };
        let eql = |actual: i32, n: usize| {
            assert_eq!(actual, i(n), "row {} column {}; {line}", row + 1, n)
        };
        match col[0] {
            "#" => {
                assert_eq!(row, 0);
                assert_eq!(
                    col[1],
                    "774EFCF54CF475373938643AC32D5529755F12C86F3FA29735E2F7D00C2309F7"
                );
            }
            "clock" => {
                let s = cfg(f(1), i(2), f(3), i(4));
                let mut quota = q(f(7));
                let planet = Planet {
                    offset: f(9),
                    speed: f(10),
                    has_time: b(11),
                };
                let mut c = Clock {
                    global: f(5),
                    end_global: f(6),
                    warned: b(14),
                    auto_departed: b(15),
                    departure_threshold: f(16),
                    ..Clock::default()
                };
                let tick = c.tick(s, planet, &mut quota, f(8), b(12), b(13));
                exact(c.global, 18);
                exact(quota.time_left, 19);
                exact(c.local, 20);
                eql(tick.phase as i32, 21);
                eql(c.warned as i32, 22);
                eql(c.auto_departed as i32, 23);
                quota.refresh_deadline(s);
                eql(quota.days_left, 24);
                eql(quota.hours_left, 25);
                quota.refresh_buying_rate(s);
                exact(quota.buying_rate, 26);
                c.finish_day(s, planet, &mut quota, b(17));
                exact(c.global, 27);
                exact(quota.time_left, 28);
                eql(quota.days_left, 29);
                eql(quota.hours_left, 30);
                exact(quota.buying_rate, 31);
                counts[0] += 1;
            }
            "phase" => {
                eql(Phase::from_normalized(f(1)) as i32, 2);
                counts[1] += 1;
            }
            "quota" => {
                let mut s = cfg(f(1), 13, 1.0, i(2));
                s.steepness = f(3);
                s.base_increase = f(4);
                s.randomizer_multiplier = f(5);
                let mut quota = Quota {
                    fulfilled_count: i(6),
                    sold: i(7),
                    target: i(8),
                    credits: i(9),
                    days_left: i(10),
                    ..q(0.0)
                };
                let broadcast = quota.rollover_host(s, f(11), f(12), |x| {
                    exact(x, 21);
                    x * 0.35 - 0.2
                });
                eql(quota.target, 13);
                eql(quota.sold, 14);
                eql(quota.fulfilled_count, 15);
                eql(broadcast.overtime, 16);
                exact(quota.time_left, 18);
                quota.apply_quota_broadcast(s, broadcast);
                eql(quota.credits, 17);
                exact(quota.time_left, 19);
                exact(quota.buying_rate, 20);
                counts[2] += 1;
            }
            "sell" => {
                let mut quota = Quota {
                    buying_rate: f(1),
                    credits: i(2),
                    sold: i(11),
                    ..q(0.0)
                };
                let amt = quota.counter_sale(&[
                    CounterItem {
                        id: i(3),
                        is_scrap: b(4),
                        scrap_value: i(5),
                    },
                    CounterItem {
                        id: i(6),
                        is_scrap: b(7),
                        scrap_value: i(8),
                    },
                ]);
                eql(quota.credits, 9);
                eql(quota.sold, 10);
                assert_eq!(quota.sold - i(11), amt);
                counts[3] += 1;
            }
            "cost" => {
                let mut terminal = Terminal {
                    credits: 1_000_000,
                    ..Terminal::default()
                };
                let kind = match i(1) {
                    0 => Purchase::Item {
                        id: 1,
                        credits_worth: i(3),
                        sale_percent: i(4),
                    },
                    // Two or more bundles are correctly rejected by the capacity check;
                    // a one-bundle quotation checks its exact price.
                    1 if i(2) > 1 => {
                        let ship = ShipState {
                            in_orbit: true,
                            travelling: false,
                            current_level: 0,
                            challenge: false,
                            existing_vehicle: false,
                            delivering_vehicle: false,
                        };
                        assert_eq!(
                            terminal.transact(
                                ship,
                                Node {
                                    kind: Purchase::StarterBundle {
                                        cost_per_bundle: i(6)
                                    },
                                    is_confirmation: true
                                },
                                i(2)
                            ),
                            Err(Reject::DropshipCapacity),
                            "{line}"
                        );
                        assert_eq!(i(6).wrapping_mul(i(2)), i(7));
                        counts[4] += 1;
                        continue;
                    }
                    1 => Purchase::StarterBundle {
                        cost_per_bundle: i(6),
                    },
                    2 => Purchase::Vehicle {
                        id: 0,
                        sticker_price: i(6),
                        sale_percent: i(5),
                    },
                    3 => Purchase::Route {
                        level: 1,
                        cost: i(6),
                    },
                    _ => panic!("{line}"),
                };
                let ship = ShipState {
                    in_orbit: true,
                    travelling: false,
                    current_level: 0,
                    challenge: false,
                    existing_vehicle: false,
                    delivering_vehicle: false,
                };
                assert_eq!(
                    terminal.transact(
                        ship,
                        Node {
                            kind,
                            is_confirmation: true
                        },
                        i(2)
                    ),
                    Ok(Action::Confirm { cost: i(7) }),
                    "{line}"
                );
                assert_eq!(terminal.credits, 1_000_000);
                counts[4] += 1;
            }
            invalid => panic!("invalid oracle row {row}: {invalid}"),
        }
    }
    assert_eq!(counts, [2200, 13, 2000, 2000, 2000]);
    println!(
        "Original IL vectors: {counts:?}; all outputs exact (f32 bit comparisons and integers)."
    );
}

#[test]
fn transaction_orders_once_and_respects_capacity() {
    let mut t = Terminal {
        credits: 60,
        ..Terminal::default()
    };
    let ship = ShipState {
        in_orbit: true,
        travelling: false,
        current_level: 0,
        challenge: false,
        existing_vehicle: false,
        delivering_vehicle: false,
    };
    let bundle = Purchase::StarterBundle {
        cost_per_bundle: 15,
    };
    assert_eq!(
        t.transact(
            ship,
            Node {
                kind: bundle,
                is_confirmation: true
            },
            1
        ),
        Ok(Action::Confirm { cost: 15 })
    );
    assert!(t.queued_items.is_empty());
    assert_eq!(
        t.transact(
            ship,
            Node {
                kind: bundle,
                is_confirmation: false
            },
            1
        ),
        Ok(Action::ItemsQueued { count: 9 })
    );
    assert_eq!(t.credits, 45);
    assert_eq!(t.queued_items, [5, 1, 1, 1, 1, 6, 6, 6, 6]);
    assert_eq!(
        t.transact(
            ship,
            Node {
                kind: bundle,
                is_confirmation: false
            },
            1
        ),
        Err(Reject::DropshipCapacity)
    );
    assert_eq!(t.credits, 45);
    let route = Purchase::Route { level: 1, cost: 10 };
    assert_eq!(
        t.transact(
            ship,
            Node {
                kind: route,
                is_confirmation: false
            },
            1
        ),
        Ok(Action::RequestTravel {
            level: 1,
            credits: 35
        })
    );
    assert_eq!(
        t.transact(
            ship,
            Node {
                kind: route,
                is_confirmation: false
            },
            1
        ),
        Err(Reject::Cooldown)
    );
}

#[test]
fn original_quota_state_machine_separates_exact_deadline() {
    let s = cfg(60., 18, 1.4, 3);
    let mut q = Quota::new(s);
    assert_eq!((q.days_left, q.hours_left, q.buying_rate), (3, 0, 0.3));
    q.time_left = 2.0;
    assert_eq!(
        q.after_revive(s, false, 0., 0., |_| unreachable!()),
        RoundGate::ActiveContract
    );
    q.time_left = 0.0;
    assert_eq!(
        q.after_revive(s, false, 0., 0., |_| unreachable!()),
        RoundGate::FireCrew
    );
    assert_eq!(
        q.after_revive(s, true, 0., 0., |_| unreachable!()),
        RoundGate::Challenge
    );
    q.sold = 140;
    q.days_left = 0;
    assert_eq!(
        q.after_revive(s, false, 0., 0., |_| 0.),
        RoundGate::Rollover { overtime: 2 }
    );
    assert_eq!(q.target, 236);
    assert_eq!(q.time_left, 3240.0);
}
