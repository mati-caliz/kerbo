use super::codec::{Corrupt, Reader, Writer};
use super::declaration_codec::{read_marking, write_marking};
use super::null_codec::{read_null_argument, write_null_argument};
use super::summary_codec::{read_flag, write_flag};
use crate::lint::java_chains::{Chain, ChainRoot, ChainStep};
use crate::lint::java_exact_roots::ExactRoot;
use crate::lint::java_null_flow::{Dereference, NullFlow, NullOrigin, NullReturn};
use crate::lint::java_resources::ResourceOrigin;

const EXACT_CONSTRUCTION: u64 = 0;
const EXACT_FACTORY: u64 = 1;
const ABSENT: u64 = 0;
const PRESENT: u64 = 1;
const ROOT_INSTANCE: u64 = 0;
const ROOT_CLASS: u64 = 1;
const ROOT_MEMBER: u64 = 2;
const ROOT_RETURNED: u64 = 3;
const ROOT_LAMBDA_PARAMETER: u64 = 4;
const ROOT_FIELD: u64 = 5;
const ORIGIN_CALL: u64 = 0;
const ORIGIN_CONSTRUCTION: u64 = 1;
const NULL_FROM_CALL: u64 = 0;
const NULL_FROM_ANNOTATED: u64 = 1;
const NULL_FROM_QUALIFIED_FIELD: u64 = 2;
const NULL_FROM_LITERAL: u64 = 3;
const NULL_FROM_INHERITED_PARAMETER: u64 = 4;

fn write_root(writer: &mut Writer, root: &ChainRoot) {
    match root {
        ChainRoot::Instance(name) => {
            writer.number(ROOT_INSTANCE);
            writer.text(name);
        }
        ChainRoot::Class(name) => {
            writer.number(ROOT_CLASS);
            writer.text(name);
        }
        ChainRoot::Member { owners, fields } => {
            writer.number(ROOT_MEMBER);
            writer.list(owners, |writer, owner| writer.text(owner));
            writer.list(fields, |writer, field| writer.text(field));
        }
        ChainRoot::Returned(chain) => {
            writer.number(ROOT_RETURNED);
            write_chain(writer, chain);
        }
        ChainRoot::LambdaParameter { slot, position } => {
            writer.number(ROOT_LAMBDA_PARAMETER);
            write_null_argument(writer, slot);
            writer.size(*position);
        }
        ChainRoot::Field { of, fields } => {
            writer.number(ROOT_FIELD);
            write_root(writer, of);
            writer.list(fields, |writer, field| writer.text(field));
        }
    }
}

fn read_root(reader: &mut Reader<'_>) -> Result<ChainRoot, Corrupt> {
    Ok(match reader.number()? {
        ROOT_INSTANCE => ChainRoot::Instance(reader.text()?),
        ROOT_CLASS => ChainRoot::Class(reader.text()?),
        ROOT_MEMBER => ChainRoot::Member {
            owners: reader.list(Reader::text)?,
            fields: reader.list(Reader::text)?,
        },
        ROOT_RETURNED => ChainRoot::Returned(Box::new(read_chain(reader)?)),
        ROOT_LAMBDA_PARAMETER => ChainRoot::LambdaParameter {
            slot: Box::new(read_null_argument(reader)?),
            position: reader.size()?,
        },
        ROOT_FIELD => ChainRoot::Field {
            of: Box::new(read_root(reader)?),
            fields: reader.list(Reader::text)?,
        },
        _ => return Err(Corrupt),
    })
}

pub(super) fn write_chain(writer: &mut Writer, chain: &Chain) {
    write_root(writer, &chain.root);
    writer.list(&chain.steps, |writer, step| {
        writer.text(&step.name);
        writer.size(step.arity);
        writer.size(step.line);
        writer.size(step.column);
        write_flag(writer, step.checked);
        writer.list(&step.class_arguments, |writer, position| writer.size(*position));
        writer.list(&step.null_arguments, |writer, position| writer.size(*position));
        writer.list(&step.text_arguments, |writer, argument| writer.text(argument));
        writer.list(&step.argument_types, |writer, argument| match argument {
            Some(declared) => {
                writer.number(PRESENT);
                writer.text(declared);
            }
            None => writer.number(ABSENT),
        });
        writer.list(&step.argument_roots, |writer, (position, root)| {
            writer.size(*position);
            write_root(writer, root);
        });
        writer.list(&step.passed_before, write_null_argument);
        write_flag(writer, step.dereferenced);
    });
    match chain.dereferenced_at {
        Some((line, column)) => {
            writer.number(PRESENT);
            writer.size(line);
            writer.size(column);
        }
        None => writer.number(ABSENT),
    }
    match &chain.passed_as {
        Some(argument) => {
            writer.number(PRESENT);
            write_null_argument(writer, argument);
        }
        None => writer.number(ABSENT),
    }
    writer.list(chain.returned.as_slice(), write_null_return);
    writer.list(&chain.nullable_root_arguments, |writer, position| {
        writer.size(*position);
    });
    writer.list(&chain.enclosing, |writer, name| writer.text(name));
    writer.list(&chain.forwarded, |writer, (position, origin)| {
        writer.size(*position);
        write_origin(writer, origin);
    });
    writer.list(chain.exact_root.as_slice(), |writer, exact| match exact {
        ExactRoot::Construction(class) => {
            writer.number(EXACT_CONSTRUCTION);
            writer.text(class);
        }
        ExactRoot::Factory { class, method, arity } => {
            writer.number(EXACT_FACTORY);
            writer.text(class);
            writer.text(method);
            writer.size(*arity);
        }
    });
}

pub(super) fn write_null_return(writer: &mut Writer, returned: &NullReturn) {
    writer.text(&returned.name);
    writer.size(returned.line);
    writer.size(returned.column);
    write_marking(writer, returned.marking);
    writer.list(returned.overriding.as_slice(), |writer, (line, column)| {
        writer.size(*line);
        writer.size(*column);
    });
}

pub(super) fn read_null_return(reader: &mut Reader<'_>) -> Result<NullReturn, Corrupt> {
    Ok(NullReturn {
        name: reader.text()?,
        line: reader.size()?,
        column: reader.size()?,
        marking: read_marking(reader)?,
        overriding: reader
            .list(|reader| Ok((reader.size()?, reader.size()?)))?
            .into_iter()
            .next(),
    })
}

pub(super) fn read_chain(reader: &mut Reader<'_>) -> Result<Chain, Corrupt> {
    Ok(Chain {
        root: read_root(reader)?,
        steps: reader.list(|reader| {
            Ok(ChainStep {
                name: reader.text()?,
                arity: reader.size()?,
                line: reader.size()?,
                column: reader.size()?,
                checked: read_flag(reader)?,
                class_arguments: reader.list(Reader::size)?,
                null_arguments: reader.list(Reader::size)?,
                text_arguments: reader.list(Reader::text)?,
                argument_types: reader.list(read_optional_text)?,
                argument_roots: reader.list(|reader| Ok((reader.size()?, read_root(reader)?)))?,
                passed_before: reader.list(read_null_argument)?,
                dereferenced: read_flag(reader)?,
            })
        })?,
        dereferenced_at: match reader.number()? {
            ABSENT => None,
            PRESENT => Some((reader.size()?, reader.size()?)),
            _ => return Err(Corrupt),
        },
        passed_as: match reader.number()? {
            ABSENT => None,
            PRESENT => Some(Box::new(read_null_argument(reader)?)),
            _ => return Err(Corrupt),
        },
        returned: reader.list(read_null_return)?.into_iter().next(),
        nullable_root_arguments: reader.list(Reader::size)?,
        enclosing: reader.list(Reader::text)?,
        forwarded: reader.list(|reader| Ok((reader.size()?, read_origin(reader)?)))?,
        exact_root: reader.list(read_exact_root)?.into_iter().next(),
    })
}

fn read_optional_text(reader: &mut Reader<'_>) -> Result<Option<String>, Corrupt> {
    match reader.number()? {
        ABSENT => Ok(None),
        PRESENT => Ok(Some(reader.text()?)),
        _ => Err(Corrupt),
    }
}

pub(super) fn write_flow(writer: &mut Writer, flow: &NullFlow) {
    write_origin(writer, &flow.origin);
    writer.list(&flow.dereferences, |writer, used| {
        writer.text(&used.name);
        writer.size(used.line);
        writer.size(used.column);
    });
    writer.list(&flow.arguments, write_null_argument);
    writer.list(&flow.passed_before, write_null_argument);
    writer.list(&flow.returns, write_null_return);
}

pub(super) fn write_origin(writer: &mut Writer, origin: &NullOrigin) {
    match origin {
        NullOrigin::Literal => writer.number(NULL_FROM_LITERAL),
        NullOrigin::Call(chain) => {
            writer.number(NULL_FROM_CALL);
            write_chain(writer, chain);
        }
        NullOrigin::Annotated => writer.number(NULL_FROM_ANNOTATED),
        NullOrigin::QualifiedField {
            owner,
            via,
            field,
            after_call,
            trusts_constructors,
        } => {
            writer.number(NULL_FROM_QUALIFIED_FIELD);
            writer.text(owner);
            writer.list(via.as_slice(), |writer, name| writer.text(name));
            writer.text(field);
            writer.number(u64::from(*after_call));
            writer.number(u64::from(*trusts_constructors));
        }
        NullOrigin::InheritedParameter { line, column, index } => {
            writer.number(NULL_FROM_INHERITED_PARAMETER);
            writer.size(*line);
            writer.size(*column);
            writer.size(*index);
        }
    }
}

pub(super) fn read_flow(reader: &mut Reader<'_>) -> Result<NullFlow, Corrupt> {
    Ok(NullFlow {
        origin: read_origin(reader)?,
        dereferences: reader.list(|reader| {
            Ok(Dereference {
                name: reader.text()?,
                line: reader.size()?,
                column: reader.size()?,
            })
        })?,
        arguments: reader.list(read_null_argument)?,
        passed_before: reader.list(read_null_argument)?,
        returns: reader.list(read_null_return)?,
    })
}

pub(super) fn write_resource_origin(writer: &mut Writer, origin: &ResourceOrigin) {
    match origin {
        ResourceOrigin::Call(chain) => {
            writer.number(ORIGIN_CALL);
            write_chain(writer, chain);
        }
        ResourceOrigin::Construction(class) => {
            writer.number(ORIGIN_CONSTRUCTION);
            writer.text(class);
        }
    }
}

pub(super) fn read_resource_origin(reader: &mut Reader<'_>) -> Result<ResourceOrigin, Corrupt> {
    match reader.number()? {
        ORIGIN_CALL => Ok(ResourceOrigin::Call(Box::new(read_chain(reader)?))),
        ORIGIN_CONSTRUCTION => Ok(ResourceOrigin::Construction(reader.text()?)),
        _ => Err(Corrupt),
    }
}

pub(super) fn read_origin(reader: &mut Reader<'_>) -> Result<NullOrigin, Corrupt> {
    Ok(match reader.number()? {
        NULL_FROM_LITERAL => NullOrigin::Literal,
        NULL_FROM_CALL => NullOrigin::Call(Box::new(read_chain(reader)?)),
        NULL_FROM_ANNOTATED => NullOrigin::Annotated,
        NULL_FROM_QUALIFIED_FIELD => NullOrigin::QualifiedField {
            owner: reader.text()?,
            via: reader.list(Reader::text)?.into_iter().next(),
            field: reader.text()?,
            after_call: reader.number()? != 0,
            trusts_constructors: reader.number()? != 0,
        },
        NULL_FROM_INHERITED_PARAMETER => NullOrigin::InheritedParameter {
            line: reader.size()?,
            column: reader.size()?,
            index: reader.size()?,
        },
        _ => return Err(Corrupt),
    })
}

fn read_exact_root(reader: &mut Reader<'_>) -> Result<ExactRoot, Corrupt> {
    Ok(match reader.number()? {
        EXACT_CONSTRUCTION => ExactRoot::Construction(reader.text()?),
        EXACT_FACTORY => ExactRoot::Factory {
            class: reader.text()?,
            method: reader.text()?,
            arity: reader.size()?,
        },
        _ => return Err(Corrupt),
    })
}
