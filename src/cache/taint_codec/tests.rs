use super::super::codec::{Corrupt, Reader, Writer};
use super::{SINK_KNOWN, read_taints, write_taints};
use crate::lint::java_receivers::Receiver;
use crate::lint::taint::{Atom, Flow, SinkKind, SinkReceiver, TaintCall, TaintMethod, TaintSink};

const HTML_ESCAPED_DANGERS: u8 = 0b0111;

fn sink(callee: &str, receiver: SinkReceiver, line: usize) -> TaintSink {
    TaintSink {
        callee: callee.to_owned(),
        receiver,
        arguments: vec![Flow::of(Atom::Parameter(0)), Flow::default()],
        line,
        column: 9,
    }
}

fn sample_methods() -> Vec<TaintMethod> {
    vec![TaintMethod {
        name: "search".to_owned(),
        owner: "UserRepository".to_owned(),
        arity: 2,
        returns: Flow {
            atoms: vec![(Atom::Source, HTML_ESCAPED_DANGERS), (Atom::Call(1), 1)],
        },
        calls: vec![TaintCall {
            name: "trim".to_owned(),
            receiver: Receiver::Type("String".to_owned()),
            receiver_flow: Flow::of(Atom::Parameter(1)),
            arguments: vec![Flow::of(Atom::Source)],
        }],
        sinks: vec![
            sink("query", SinkReceiver::Type("JdbcTemplate".to_owned()), 12),
            sink(
                "exec",
                SinkReceiver::StaticField {
                    owner: "Shell".to_owned(),
                    field: "RUNTIME".to_owned(),
                },
                14,
            ),
            sink("File", SinkReceiver::Constructor("File".to_owned()), 16),
            sink("send", SinkReceiver::Known(SinkKind::Html), 18),
        ],
    }]
}

#[test]
fn every_atom_and_sink_receiver_survives_the_round_trip() {
    let methods = sample_methods();
    let mut writer = Writer::default();
    write_taints(&mut writer, &methods);
    let bytes = writer.into_bytes();
    assert_eq!(read_taints(&mut Reader::new(&bytes)), Ok(methods));
}

const UNKNOWN_TAG: u64 = 9;

fn method_header(writer: &mut Writer) {
    writer.size(1);
    writer.text("search");
    writer.text("UserRepository");
    writer.size(0);
}

fn method_with_one_sink(write_receiver: impl FnOnce(&mut Writer)) -> Vec<u8> {
    let mut writer = Writer::default();
    method_header(&mut writer);
    writer.size(0);
    writer.size(0);
    writer.size(1);
    writer.text("send");
    write_receiver(&mut writer);
    writer.into_bytes()
}

#[test]
fn an_unknown_atom_is_corrupt() {
    let mut writer = Writer::default();
    method_header(&mut writer);
    writer.size(1);
    writer.number(UNKNOWN_TAG);
    let bytes = writer.into_bytes();
    assert_eq!(read_taints(&mut Reader::new(&bytes)), Err(Corrupt));
}

#[test]
fn an_unknown_sink_receiver_or_kind_is_corrupt() {
    let unknown_receiver = method_with_one_sink(|writer| writer.number(UNKNOWN_TAG));
    let unknown_kind = method_with_one_sink(|writer| {
        writer.number(SINK_KNOWN);
        writer.size(SinkKind::ALL.len());
    });
    for bytes in [unknown_receiver, unknown_kind] {
        assert_eq!(read_taints(&mut Reader::new(&bytes)), Err(Corrupt));
    }
}
