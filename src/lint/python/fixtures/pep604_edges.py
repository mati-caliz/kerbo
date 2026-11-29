from typing import Optional, Union


def anidados(
    e: Optional[(int)],
    f: Optional[int, str],
    g: Optional[(int, str)],
) -> None:
    pass


def uniones(
    a: Union[int],
    b: Union[(int)],
    c: Union[(int, str)],
    d: Union[int, (str, bytes)],
    e: Union[
        int
        | str
    ],
    f: Union[int, Optional[str]],
) -> None:
    pass


type Alias = Optional[int]
type Otra = Union[int, str]
