# Medir y probar en una terminal real

Las pruebas de `cargo test` no ven la imagen Kitty. Para lo que el usuario ve o siente, se prueba en un panel de Rex y se cierra por PID al terminar.

## Abrir un tablero de prueba en Rex

```sh
rex split --focus=false -b "$REX_BLOCK" -- env PLIEGO_NO_UPDATE=1 target/release/pliego /ruta/board.pliego
pgrep -f "release/pliego .*board.pliego"   # anotar el PID; al final: kill <pid>
```

- `rex capture` solo devuelve texto: la imagen Kitty y los avisos no salen ahí.
- Mouse simulado: `rex send -b <bloque> $'\e[<65;400;300M'` es un paso de rueda hacia abajo (`64` hacia arriba). Con el modo 1016, las coordenadas son píxeles.
- `PLIEGO_TRACE=<archivo>` escribe una línea por cuadro: ms de dibujo, ms de envío y bytes.

## Presupuesto (T10)

Con un tablero de 200 elementos (cajas, elipses, rombos, flechas unidas, tinta y texto) y el binario release:

| Medida | Cómo | Meta | Medido (0.1.1) |
|---|---|---|---|
| RAM | `ps -o rss= -p <pid>` | < 30 MB | 15,3 MB |
| CPU en reposo | `ps -o time=` sin cambio en 30 s | 0 | 0 |
| 100 pasos de rueda | diferencia de `ps -o time=` | < 0,98 s (`leaf board`) | 0,04 s |
| Binario | tamaño de `target/release/pliego` | < 5 MB | 1,48 MB |

## cmux

- cmux solo acepta su CLI desde procesos que corren dentro de cmux. Desde Rex no se pueden abrir paneles en cmux: el usuario corre `pliego open` en una terminal de cmux.
- Si cmux se abre desde una terminal de Rex (`open -a cmux`), sus terminales heredan `REX_BLOCK`.

## Auto-update

Prueba de punta a punta con un HOME de prueba en el scratchpad:

```sh
curl -fsSL https://github.com/Andss-ye/pliego/releases/download/vX.Y.Z/pliego-installer.sh -o inst.sh
env -u XDG_CONFIG_HOME -u XDG_CACHE_HOME HOME=$H sh inst.sh -q    # versión anterior
# abrir un tablero con ese HOME en Rex: lanza pliego-update en segundo plano
$H/.local/bin/pliego --version                                 # pasa a la versión nueva
cat $H/.cache/pliego/version                                   # al reabrir; condición del aviso
```
