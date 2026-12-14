---
name: pliego
description: Dibujar diagramas (arquitectura, infraestructura, flujos, wireframes) en un tablero pliego que se ve al lado en la terminal. Usar cuando el usuario pida un diagrama, un dibujo o una explicación visual, cuando diga «dibújalo», «en el tablero», «en pliego», o cuando llegue un mensaje que empieza con «[pliego <ruta>]».
---

# pliego

pliego muestra un archivo `.pliego` en un panel al lado y se redibuja cada vez que el archivo cambia. Tú solo escribes texto: el usuario ve aparecer el dibujo.

## Flujo

1. `pliego open <archivo>.pliego`: lo abre a la derecha (Rex o cmux). Si ya está abierto, no hace nada. Úsalo una vez por tablero.
2. Agrega con `pliego add` y posiciones relativas; no calcules coordenadas:
   ```sh
   pliego add auth.pliego <<'EOF'
   box web "App web" color=blue fill=semi
   box api "API Gateway"
   ellipse db "Postgres" below=api color=green fill=semi
   frame back "Backend" around=api,db
   arrow web -> api "POST /login"
   arrow api -> db "SQL"
   EOF
   ```
   Escribe los ids creados. Sin posición, cada forma va a la derecha de la anterior.
3. `pliego png <archivo>` guarda una imagen y escribe su ruta: léela para revisar tu dibujo. Si el archivo tiene un error, escribe la línea y sale con código 1.
4. Para compartir: `pliego export <archivo> salida.svg|png|excalidraw`. Un `.excalidraw` se trae con `pliego import a.excalidraw`.

## Formato (una línea por elemento)

```
pliego 1 style=draw                     cabecera; style: sketch (defecto), draw, clean
box|ellipse|diamond|note|frame ID "texto" [x y ancho alto]
text ID "texto" [x y]
arrow [ID] DESDE -> HASTA "etiqueta"    DESDE/HASTA: un id o x,y
line|ink ID x,y x,y …
```

- Posición (solo en `add`, sin coordenadas): `right-of=ID`, `left-of=ID`, `below=ID`, `above=ID`; marcos: `around=ID,ID`.
- Atributos: `color=` black grey red orange yellow green blue violet o `#rrggbb` · `fill=` none semi solid hachure cross · `dash=` dashed dotted · `size=` s m l xl · `style=` sketch draw clean · `font=` sans mono · `head=` none start both · `text=` color del texto (sin él, el que mejor se lee sobre el relleno) · `align=` top-left top top-right left right bottom-left bottom bottom-right o `x,y` entre 0 y 1 (`align=0.3,0.75`) (sin él, centro).
- Los ids son letras, números, `_ - .`. Lo que vale por defecto no se escribe.

## Reglas

- El tablero es del usuario: no muevas ni borres lo que no creaste, salvo que te lo pida.
- Para cambiar algo existente, edita su línea en el archivo; para agregar, usa `pliego add`.
- Pocos elementos y etiquetas cortas: un diagrama se entiende de un vistazo.
- Un color por capa o rol (por ejemplo azul cliente, violeta servicios, verde datos).
- Un mensaje `[pliego <ruta> · selección: a, b] pedido` viene del tablero: trabaja sobre ese archivo y esos ids.
