//! Scripted loopback replies exercise the client independently of the normal host.
use lre_original_replication::{
    lobby::{rejected, Action, Hello, Reply, Request, Snapshot},
    lobby_transport::{bind_local, recv, send, LocalConnection, ReliableMessages},
};
use std::io::{ErrorKind, Write};
use std::net::TcpStream;
use std::time::Duration;

fn pair() -> (LocalConnection, TcpStream) {
    let listener = bind_local(0).unwrap();
    let client = LocalConnection::connect(listener.local_addr().unwrap()).unwrap();
    let (host, _) = listener.accept().unwrap();
    host.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    (client, host)
}

fn state(rev: u64) -> Snapshot {
    Snapshot {
        rev,
        members: vec![1],
        crew: Default::default(),
        terminal_holder: None,
        credits: 10,
        queued_slots: vec![],
        current_level: 0,
        quota: 0,
        days_left: 1,
    }
}

fn join() -> Request {
    Request::Join {
        hello: Hello::stock(17),
    }
}
fn joined(seed: i32) -> Reply {
    Reply::Joined {
        peer: 1,
        hello: Hello::stock(seed),
        state: state(4),
    }
}
fn poll(seq: u64) -> Request {
    Request::Act {
        seq,
        op: Action::Poll,
    }
}
fn result(seq: u64, state: Snapshot) -> Reply {
    Reply::Result {
        seq,
        code: "snapshot".into(),
        cost: None,
        state,
    }
}

fn exchange(client: &mut LocalConnection, host: &mut TcpStream, req: Request, reply: Reply) {
    send(host, &reply).unwrap();
    assert_eq!(client.request(&req).unwrap(), reply);
    assert_eq!(recv::<_, Request>(host).unwrap(), req);
}

fn connected() -> (LocalConnection, TcpStream) {
    let (mut client, mut host) = pair();
    exchange(&mut client, &mut host, join(), joined(17));
    (client, host)
}

#[test]
fn crew_pose_must_belong_to_an_active_member() {
    let (mut client, mut host) = connected();
    let mut s = state(5);
    s.crew.insert(
        99,
        lre_original_replication::crew_motion::CrewPose {
            tick: 1,
            root_mm: [0; 3],
            yaw_cdeg: 0,
            pitch_cdeg: 0,
            grounded: true,
            walking: false,
            sprinting: false,
            jumping: false,
        },
    );
    send(&mut host, &result(1, s)).unwrap();
    assert_eq!(
        client.request(&poll(1)).unwrap_err().kind(),
        ErrorKind::InvalidData
    );
}

#[test]
fn join_requires_matching_hello_and_reply_kind() {
    for reply in [joined(18), result(1, state(4))] {
        let (mut client, mut host) = pair();
        send(&mut host, &reply).unwrap();
        assert_eq!(
            client.request(&join()).unwrap_err().kind(),
            ErrorKind::InvalidData
        );
    }
}

#[test]
fn polls_allow_identical_snapshots_revision_jumps_and_recoverable_rejections() {
    let (mut client, mut host) = connected();
    exchange(&mut client, &mut host, poll(1), result(1, state(4)));
    exchange(&mut client, &mut host, poll(3), rejected("sequence"));
    let mut next = state(9);
    next.members.push(2);
    exchange(&mut client, &mut host, poll(2), result(2, next.clone()));
    exchange(&mut client, &mut host, poll(3), result(3, next));
}

#[test]
fn late_duplicate_or_inconsistent_reply_closes_connection() {
    let mut conflict = state(7);
    conflict.credits += 1;
    for reply in [
        result(1, state(7)),
        result(2, state(6)),
        result(2, conflict),
        joined(17),
    ] {
        let (mut client, mut host) = connected();
        exchange(&mut client, &mut host, poll(1), result(1, state(7)));
        send(&mut host, &reply).unwrap();
        // A valid-looking frame already in the stream must never be reused for a retry.
        send(&mut host, &result(2, state(8))).unwrap();
        assert_eq!(
            client.request(&poll(2)).unwrap_err().kind(),
            ErrorKind::InvalidData
        );
        assert_eq!(
            client.request(&poll(2)).unwrap_err().kind(),
            ErrorKind::NotConnected
        );
    }
}

#[test]
fn framing_error_prevents_reuse_of_unread_bytes() {
    let (mut client, mut host) = connected();
    host.write_all(&0u16.to_be_bytes()).unwrap();
    send(&mut host, &result(1, state(4))).unwrap();
    assert_eq!(
        client.request(&poll(1)).unwrap_err().kind(),
        ErrorKind::InvalidData
    );
    assert_eq!(
        client.request(&poll(1)).unwrap_err().kind(),
        ErrorKind::NotConnected
    );
}

#[test]
fn replay_cannot_succeed_even_when_the_request_number_is_reused() {
    let (mut client, mut host) = connected();
    exchange(&mut client, &mut host, poll(1), result(1, state(4)));
    send(&mut host, &result(1, state(4))).unwrap();
    assert_eq!(
        client.request(&poll(1)).unwrap_err().kind(),
        ErrorKind::InvalidData
    );
}

#[test]
fn membership_must_match_join_and_departure() {
    let (mut client, mut host) = pair();
    let mut missing = state(5);
    missing.members.clear();
    send(
        &mut host,
        &Reply::Joined {
            peer: 1,
            hello: Hello::stock(17),
            state: missing.clone(),
        },
    )
    .unwrap();
    assert_eq!(
        client.request(&join()).unwrap_err().kind(),
        ErrorKind::InvalidData
    );

    let (mut client, mut host) = connected();
    send(&mut host, &result(1, missing.clone())).unwrap();
    assert_eq!(
        client.request(&poll(1)).unwrap_err().kind(),
        ErrorKind::InvalidData
    );

    let (mut client, mut host) = connected();
    let leave = Request::Act {
        seq: 1,
        op: Action::Leave,
    };
    let left = Reply::Result {
        seq: 1,
        code: "left".into(),
        cost: None,
        state: missing,
    };
    exchange(&mut client, &mut host, leave, left);
    assert_eq!(
        client.request(&poll(2)).unwrap_err().kind(),
        ErrorKind::NotConnected
    );
}
