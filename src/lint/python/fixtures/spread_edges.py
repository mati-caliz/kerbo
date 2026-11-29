a = {"x": 1}
c = {"y": 2}

entre_parentesis = {**a, **({"b": 1})}
doble_parentesis = {**a, **(({"b": 1}))}
vacio = {**a, **{}, **c}
vacio_al_final = {**a, **{}}
coma_final = {**a, **{"b": 1,},}
con_comentario = {
    **a,
    **{  # adentro
        "b": 1,
    },
}
con_continuacion = {**a, **\
    {"b": 1}}
parentesis_con_comentario = {
    **a,
    **(
        # antes
        {"b": 1}
    ),
}
