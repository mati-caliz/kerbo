use super::modifiers::type_declaration_modifiers;
use super::modules::visit_module;
use super::types::{annotations_among, is_annotation, type_parameters_rest};
use tree_sitter::Node;

use super::{PLUS_FOUR, PLUS_TWO, Visited, Visitor, ZERO, child_of_kind, named_children};
use crate::formatter::java::doc::Indent;
use crate::formatter::java::output::BlankLineWanted;

const TYPE_ANNOTATIONS: [&str; 4] = [
    "org.jspecify.annotations.NonNull",
    "org.jspecify.annotations.Nullable",
    "org.checkerframework.checker.nullness.qual.NonNull",
    "org.checkerframework.checker.nullness.qual.Nullable",
];

fn is_type_declaration(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "record_declaration"
            | "annotation_type_declaration"
    )
}

// `visitCompilationUnit`: el paquete, los imports y las declaraciones, con una línea en blanco
// entre cada grupo.
pub fn visit_compilation_unit<'tree>(v: &mut Visitor<'tree>, program: Node<'tree>) -> Visited {
    let children = named_children(program);
    if let Some(first) = children.first() {
        v.record_markdown_javadoc(*first);
    }
    let package = children
        .first()
        .copied()
        .filter(|child| child.kind() == "package_declaration");
    let mut after_first_token = package.is_some();
    let position = usize::from(package.is_some());
    if let Some(package) = package {
        v.mark_for_partial_format();
        visit_package(v, package)?;
        v.builder.forced_break();
    }
    v.drop_empty_declarations()?;
    let imports: Vec<Node<'tree>> = children
        .iter()
        .skip(position)
        .take_while(|child| child.kind() == "import_declaration")
        .copied()
        .collect();
    if !imports.is_empty() {
        if after_first_token {
            v.blank_line_wanted(BlankLineWanted::Yes);
        }
        for import in &imports {
            v.mark_for_partial_format();
            v.blank_line_wanted(BlankLineWanted::Preserve);
            visit_import(v, *import)?;
            v.builder.forced_break();
        }
        after_first_token = true;
    }
    v.drop_empty_declarations()?;
    for declaration in children.iter().skip(position.saturating_add(imports.len())) {
        if declaration.kind() == "module_declaration" {
            if after_first_token {
                v.blank_line_wanted(BlankLineWanted::Yes);
            }
            v.mark_for_partial_format();
            visit_module(v, *declaration)?;
            v.builder.forced_break();
            continue;
        }
        if !is_type_declaration(*declaration) {
            return Err(Visitor::unsupported(*declaration));
        }
        if after_first_token {
            v.blank_line_wanted(BlankLineWanted::Yes);
        }
        v.mark_for_partial_format();
        v.scan(*declaration)?;
        v.builder.forced_break();
        after_first_token = true;
        v.drop_empty_declarations()?;
    }
    v.mark_for_partial_format();
    Ok(())
}

pub fn visit_package<'tree>(v: &mut Visitor<'tree>, package: Node<'tree>) -> Visited {
    let children = named_children(package);
    let annotations = annotations_among(&children);
    let name = children
        .iter()
        .copied()
        .find(|child| !is_annotation(*child))
        .ok_or_else(|| Visitor::unsupported(package))?;
    if !annotations.is_empty() {
        for annotation in annotations {
            v.builder.forced_break();
            v.scan(annotation)?;
        }
        v.builder.forced_break();
    }
    v.builder.open(PLUS_FOUR);
    v.token("package")?;
    v.builder.space();
    v.visit_name(name)?;
    v.builder.close();
    v.token(";")
}

pub fn visit_import<'tree>(v: &mut Visitor<'tree>, import: Node<'tree>) -> Visited {
    let children = named_children(import);
    let name = children
        .iter()
        .copied()
        .find(|child| matches!(child.kind(), "identifier" | "scoped_identifier"))
        .ok_or_else(|| Visitor::unsupported(import))?;
    let qualified = v.text(name);
    if TYPE_ANNOTATIONS.contains(&qualified)
        && let Some(simple) = qualified.rsplit('.').next()
    {
        v.type_annotation_simple_names.insert(simple.to_owned());
    }
    v.sync(import)?;
    v.token("import")?;
    v.builder.space();
    if v.peek_is("static") {
        v.token("static")?;
        v.builder.space();
    }
    v.visit_name(name)?;
    if children.iter().any(|child| child.kind() == "asterisk") {
        v.token(".")?;
        v.token("*")?;
    }
    v.token(";")
}

// `visitClassDeclaration`: modificadores, `class X`, los parámetros de tipo, `extends`,
// `implements` y `permits`, y el cuerpo.
pub fn visit_class_declaration<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.record_markdown_javadoc(node);
    v.sync(node)?;
    let modifiers = child_of_kind(node, "modifiers");
    type_declaration_modifiers(v, modifiers)?;
    let is_interface = node.kind() == "interface_declaration";
    let type_parameters = node.child_by_field_name("type_parameters");
    let superclass = node
        .child_by_field_name("superclass")
        .and_then(|superclass| named_children(superclass).first().copied());
    let interfaces = if is_interface {
        child_of_kind(node, "extends_interfaces")
    } else {
        node.child_by_field_name("interfaces")
    };
    let interface_types: Vec<Node<'tree>> = interfaces
        .and_then(|clause| child_of_kind(clause, "type_list"))
        .map(named_children)
        .unwrap_or_default();
    let permits_types: Vec<Node<'tree>> = node
        .child_by_field_name("permits")
        .and_then(|clause| child_of_kind(clause, "type_list"))
        .map(named_children)
        .unwrap_or_default();
    v.token(if is_interface { "interface" } else { "class" })?;
    v.builder.space();
    let name = node
        .child_by_field_name("name")
        .ok_or_else(|| Visitor::unsupported(node))?;
    v.token(v.text(name))?;
    if type_parameters.is_some() {
        v.token("<")?;
    }
    v.builder.open(PLUS_FOUR);
    if let Some(type_parameters) = type_parameters {
        let has_more = superclass.is_some() || !interface_types.is_empty() || !permits_types.is_empty();
        type_parameters_rest(v, type_parameters, if has_more { PLUS_FOUR } else { ZERO })?;
    }
    if let Some(superclass) = superclass {
        v.builder.break_to_fill(" ");
        v.token("extends")?;
        v.builder.space();
        v.scan(superclass)?;
    }
    let keyword = if is_interface { "extends" } else { "implements" };
    class_declaration_type_list(v, keyword, &interface_types)?;
    class_declaration_type_list(v, "permits", &permits_types)?;
    finish_with_body(v, node)
}

// El encabezado de un enum o de una anotación: javadoc, modificadores y el grupo de la palabra clave.
pub fn open_type_header<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>, indent: Indent) -> Visited {
    v.record_markdown_javadoc(node);
    v.sync(node)?;
    v.builder.open(ZERO);
    type_declaration_modifiers(v, child_of_kind(node, "modifiers"))?;
    v.builder.open(indent);
    Ok(())
}

pub fn close_type_header<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.builder.break_op(" ", Indent::ZERO);
    let name = node
        .child_by_field_name("name")
        .ok_or_else(|| Visitor::unsupported(node))?;
    v.token(v.text(name))?;
    v.builder.close();
    v.builder.close();
    Ok(())
}

pub fn finish_with_body<'tree>(v: &mut Visitor<'tree>, node: Node<'tree>) -> Visited {
    v.builder.close();
    let body = node
        .child_by_field_name("body")
        .ok_or_else(|| Visitor::unsupported(node))?;
    add_body_declarations(v, &named_children(body))?;
    v.drop_empty_declarations()
}

pub fn class_declaration_type_list<'tree>(
    v: &mut Visitor<'tree>,
    keyword: &str,
    types: &[Node<'tree>],
) -> Visited {
    if types.is_empty() {
        return Ok(());
    }
    v.builder.break_to_fill(" ");
    v.builder.open(if types.len() > 1 { PLUS_FOUR } else { ZERO });
    v.token(keyword)?;
    v.builder.space();
    for (position, each) in types.iter().enumerate() {
        if position > 0 {
            v.token(",")?;
            v.builder.break_op(" ", Indent::ZERO);
        }
        v.scan(*each)?;
    }
    v.builder.close();
    Ok(())
}

// `addBodyDeclarations`: los miembros de una clase, con línea en blanco entre los que no son
// campos (o tienen javadoc) y las que había entre campos.
pub fn add_body_declarations<'tree>(v: &mut Visitor<'tree>, declarations: &[Node<'tree>]) -> Visited {
    v.builder.space();
    v.token_break_trailing_comment("{", PLUS_TWO)?;
    if declarations.is_empty() {
        v.blank_line_wanted(BlankLineWanted::No);
        v.builder.open(ZERO);
        if v.peek_is(";") {
            v.builder.open(PLUS_TWO);
            v.drop_empty_declarations()?;
            v.builder.close();
            v.builder.forced_break();
        }
        v.token_indented("}", PLUS_TWO)?;
        v.builder.close();
        return Ok(());
    }
    v.builder.open(ZERO);
    add_member_list(v, declarations, true)?;
    v.blank_line_wanted(BlankLineWanted::No);
    v.token_indented("}", PLUS_TWO)?;
    v.builder.close();
    Ok(())
}

// Los miembros de un `enum` después de las constantes: sin llaves y sin conservar la línea en
// blanco de antes del primero.
pub fn add_members<'tree>(v: &mut Visitor<'tree>, declarations: &[Node<'tree>]) -> Visited {
    if declarations.is_empty() {
        return Ok(());
    }
    add_member_list(v, declarations, false)
}

fn add_member_list<'tree>(
    v: &mut Visitor<'tree>,
    declarations: &[Node<'tree>],
    preserve_first_blank_line: bool,
) -> Visited {
    v.builder.open(PLUS_TWO);
    let mut last_one_got_blank_line_before = false;
    for (position, declaration) in declarations.iter().enumerate() {
        v.drop_empty_declarations()?;
        v.builder.forced_break();
        let this_one_gets_blank_line_before =
            !matches!(declaration.kind(), "field_declaration" | "constant_declaration")
                || has_javadoc(v, *declaration);
        if position == 0 && preserve_first_blank_line {
            v.blank_line_wanted(BlankLineWanted::Preserve);
        } else if this_one_gets_blank_line_before || last_one_got_blank_line_before {
            v.blank_line_wanted(BlankLineWanted::Yes);
        }
        v.mark_for_partial_format();
        v.scan(*declaration)?;
        last_one_got_blank_line_before = this_one_gets_blank_line_before;
    }
    v.drop_empty_declarations()?;
    v.builder.forced_break();
    v.builder.close();
    v.builder.forced_break();
    v.mark_for_partial_format();
    Ok(())
}

// `javadocPosition`: si entre los comentarios de antes del primer token hay un javadoc.
pub fn has_javadoc<'tree>(v: &Visitor<'tree>, declaration: Node<'tree>) -> bool {
    let input = v.builder.input;
    input.token_at(declaration.start_byte()).is_some_and(|token| {
        input.toks_before(token).iter().any(|tok| {
            let text = &input.tok(*tok).text;
            text.starts_with("/**") || text.starts_with("///")
        })
    })
}
