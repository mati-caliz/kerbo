pass

x = f'''{y  # c
}'''
a = f"""{
    x # one
    # two
    :>{w}} z {  # open
    b }"""
b = f'''{x # c
!r}'''
c = [
    # fmt: off
    1,  2,
    # fmt: on
]
if (
    # fmt: off
    a.
    b
    # fmt: on
):
    pass
d = f'''
{
40 # forty
+  # plus
2  # two
}'''
e = t'''{(
    1,  # Force lexer metadata reconstruction.
    "\"#")=}'''
g = t'''{(
    1,  # keep
    "\"#")}'''
h = {
    "now": 1,
    # fmt: off
    # why
    "later": call(
        # note
        "a", "b", "c"
    ),
    # fmt: on
}
i = rf'\\'
j = Rf'\\\\'
k = rf'''\\'''
self.assertEqual(f'expr={ {x: y for x, y in [(1, 2), ]}}',
                 'expr={1: 2}')
