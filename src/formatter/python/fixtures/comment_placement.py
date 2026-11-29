value = (
    record  # del valor
    .attribute
)
value = (
    record.  # suelto
    attribute
)
total = (
    first  # del primero
    + second
)
total = (
    first
    +  # del operador
    second
)
flag = (
    left
    and  # del and
    right
)
negated = (
    not  # del not
    ready
)
negated_sign = (
    -  # del signo
    amount
)
if (named :=  # del walrus
    compute()):
    pass
mapping = {
    **  # del desempaque
    defaults,
    "key":  # del valor
    1,
}
result = call(
    # adentro de la llamada
)
result = call(  # en la línea del paréntesis
    argument,
)
chosen = (
    yes if  # del if
    condition else  # del else
    no
)
spread = [
    *  # de la estrella
    items,
]
part = items[
    start:  # del inicio
    stop:  # del fin
    step
]
part = items[  # del corchete
    index
]
part = items[
    # suelto en el slice
    :
]
comprehension = {
    key: value  # del par
    for key, value in pairs.items()  # del for
}
comprehension = [
    item
    for  # del for
    item in  # del in
    items
    if  # del if
    item
]
reader = (
    lambda  # antes de los parámetros
    first, second: first
)
reader = (
    lambda first, second:  # después de los parámetros
    first
)
reader = lambda: (  # adentro del cuerpo
    value
)
reader = lambda: (
    # antes del cuerpo
    value
)
reader = lambda first, second, third: some_function_with_a_long_name(first, second, third, keyword=True)
reader = lambda first: mapping_with_a_very_long_name_that_goes_on[first]["and another key that is long"]
reader = lambda first: first + second + third + fourth + fifth + sixth + seventh + eighth + ninth + tenth
reader = lambda first: [element for element in first if element is not None and element.ready and element.valid]
reader = lambda *arguments, **keywords: (arguments, keywords)
reader = lambda first=(1, 2), /, second=3, *, third: (first, second, third)


def parameters(
    first,  # del primero
    /,  # de la barra
    second,
    *,  # de la estrella
    third,
    fourth: int  # de la anotación
    = 4,
):
    pass


def annotated(
    first  # antes de los dos puntos
    : int,
):
    pass


outcome = call(
    keyword=  # del argumento
    value,
    other=(  # del valor
        value
    ),
)

with (
    first_context  # del contexto
    as  # suelto
    target,
    second_context as other,
):
    pass


# antes de la función, separado

def after_comment():
    pass
# pegado a la clase
class Pegada:
    pass


comparison = left is not right and left not in right or left == right != other < more <= most > less >= least
power = base ** exponent ** another
mixed = a + b * c - d / e // f % g @ h << i >> j & k | l ^ m
nested_boolean = (first and second) or (third and not fourth) or (fifth if sixth else seventh)
long_condition = this_is_a_really_long_name_for_a_value and another_really_long_name_for_a_value or yet_another_long_name
long_arithmetic = this_is_a_really_long_name_for_a_value + another_really_long_name_for_a_value * yet_another_long_name


match command:
    case Point(x=0, y=0) | Point(x=1, y=1) | Point(x=2, y=2) | Point(x=3, y=3) | Point(x=4, y=4):
        pass
    case [first, second, *rest] if first > second and rest and len(rest) > 10 and all(rest):
        pass
    case {"key": value, "other": other_value, "third": third_value, "fourth": fourth_value, **rest}:
        pass
    case ("a really long string pattern that goes on" | "another really long string pattern here"):
        pass
    case Class(first_attribute_name, second_attribute_name, third_attribute_name, fourth=4):
        pass


def annotated_assignments():
    tupled: (first_element_type, second_element_type, third_element_type_name) = make_a_tuple_value()
    listed: [first_element_type, second_element_type, third_element_type_name] = make_a_list_value()
    empty_list: [] = []
    mapped: {first_key_type: first_value_type, second_key_type: second_value_type_name} = make_it()
    empty_dict: {} = {}
    negated: -some_really_long_function_name_returning_a_type(with_an_argument, and_another) = value
    yielded: (yield some_really_long_value_to_yield_from_the_generator_function_here_and_more) = 1
    bare_yield: (yield) = 1
    called: some_really_long_function_name_returning_a_type(with_an_argument, and_another) = value
    empty_call: some_really_long_function_name_returning_a_type_without_any_arguments_at_all() = value
    parenthesized_call: (some_really_long_function_name_returning_a_type_without_any_arguments)() = 1
    joined: "some really long string annotation that goes on and on and on " "and is implicitly concatenated, so it never fits" = 1
    single: "some really long string annotation that goes on and is not implicitly concatenated at all" = 1
    lambda_annotation: lambda: some_really_long_function_name_returning_a_type(with_an_argument) = 1
    attribute: some_really_long_module_name.some_really_long_attribute_name.another_attribute_name = 1
    parenthesized_attribute: (some_really_long_module_name_that_is_parenthesized).attribute_name = 1
    named: some_really_long_name_for_an_annotation_that_is_just_a_name_and_nothing_else_at_all = 1


match command:
    case [first_element, second_element] | {"first_key": first_value, "second_key": second_value}:
        pass
    case Point(first_coordinate, second_coordinate) | Point(third_coordinate, fourth_coordinate):
        pass
    case [first_element, second_element, third_element, fourth_element, fifth_element] as captured:
        pass
    case (first_alternative_pattern | second_alternative_pattern | third_alternative_pattern) as alias:
        pass
    case {"first_key": first_value, "second_key": second_value, "third_key": third_value} | None:
        pass
    case None | {"first_key": first_value, "second_key": second_value, "third_key": third_value}:
        pass
    case Point() | Point(first_coordinate_name, second_coordinate_name, third_coordinate_name_long):
        pass
    case [] | [first_element_name, second_element_name, third_element_name, fourth_element_name]:
        pass
