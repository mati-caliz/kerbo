def body():
    value   =   1
    # fmt: off
    kept   =   2
    # fmt: on
    # fmt: off
    again   =   3
    # fmt: on


def at_the_end():
    done   =   1
    # fmt: off
    # nothing after


for item in items:
    pass
    # fmt: off
    untouched   = item
    # fmt: on
    # fmt: off
    also   = item


value = 1 + \
    2  # fmt: skip
other   =   [
    1,
]; extra  =  2  # fmt: skip
spaced  =  1 ;  # fmt: skip
