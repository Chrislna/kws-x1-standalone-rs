# KWS-X1 Large

Versión experimental para el KOWSI KWS-X1, basada en el proyecto de [kralonur](https://github.com/kralonur/kws-x1-standalone-rs) con los cambios del fork de Chrislna. No se ha probado en hardware. Conserva una versión que ya te funcione y su flasher.

## La grabación sigue después de un corte

Si el medidor se queda sin corriente mientras graba, la grabación ya no termina ahí. Vale
igual si lo desenchufas, si cambias de cargador o si el cargador corta al negociar.

- Al volver la corriente, sigue en cuanto pasan 10 mA, o lo que tengas en End below si es
  más. Sale CSV CONTINUES y el punto rojo de siempre.
- Sin consumo se queda esperando. Así puedes enchufar el medidor al ordenador y exportar
  sin que añada filas. Izquierda + derecha la continúa sin esperar.
- Sigue con el mismo intervalo. El medidor no tiene reloj, así que no sabe cuánto duró el
  corte: el tiempo sigue desde la última fila y cuenta solo lo grabado. Los mAh y los Wh
  tampoco incluyen lo que pasara con el medidor apagado.
- En cada corte se pierde, como mucho, lo que faltaba para la siguiente fila y lo que
  tarda en arrancar.
- **No continúa si la paraste**, a mano o sola con AUTO al acabar la carga, ni si está
  llena. Exportarla también la da por terminada.
- Si terminas y desenchufas sin parar, lo siguiente que conectes se añadirá a la misma
  grabación. Para evitarlo, páralo antes con izquierda + derecha.
- Con AUTO encendido, una grabación que empezaste a mano y se cortó también para sola al
  acabar la carga.
- Las grabaciones hechas con una versión anterior no continúan. Las nuevas se leen bien
  si vuelves atrás.
- Caben cinco filas menos: 4 h 15 min a 3 s, igual que antes, y a 30 s 42 h 35 min.

Funciona en un medidor real.

## Capacidad estimada de la batería

Al grabar la carga de una batería externa, el resumen dice cuántos mAh ha ganado, contados
como en su etiqueta. Está en el Excel, en **Batería estimada (mAh)**, y en la pantalla
SUMMARY, en **Battery**.

- Para compararla con la etiqueta, empieza con la batería vacía y graba hasta que la
  corriente casi llegue a cero. Si no estaba vacía, solo dice lo que ha entrado esa vez,
  y sale algo de más: cerca del final la celda pasa de 4 V y cada mAh lleva más energía.
- Es distinta de Carga (mAh), que cuenta los mAh que pasan por el cable. A 9 V hacen falta
  menos que a 5 V para meter lo mismo.
- Sale de la energía: Wh × 1000 × rendimiento ÷ voltaje de celda. Da igual cuántas celdas
  lleve y cómo estén unidas (2S, 2P, 4S), porque los Wh son los mismos.
- El **rendimiento** es la parte que se queda en la batería; el resto se pierde al cargar.
  De partida es un 85 %, por la prueba de un solo modelo: uno de 38,5 Wh pidió unos 45. En
  otro puede cambiar varios puntos, y el resultado cambia lo mismo. Más abajo está cómo
  medir el de la tuya.
- El **voltaje de celda** es de 3,7 V, el de casi todas las etiquetas. Si la tuya pone
  otro, como 3,6 o 3,85 V, usa ese.
- Los aspiradores, las herramientas y otros aparatos suelen dar los mAh al voltaje de toda
  la batería, por ejemplo 14,4 o 21,6 V. Pon ese en lugar del de celda para compararlos.
- En el Excel puedes cambiar los dos y se recalcula. En la pantalla son fijos.
- Para ver el desgaste, repite la prueba igual cada cierto tiempo y compara: el cambio es
  más fiable que el número suelto.
- Solo vale para cargas. Si grabas la batería dando corriente, no hagas caso de ese valor.
  Con un móvil encendido saldrá de más, porque gasta mientras carga.

**Medir el rendimiento de la tuya.** Hacen falta dos grabaciones seguidas, una cargándola
y otra descargándola. De cada una se usa la Energía (Wh) del Excel.

1. Con la batería al 0 %, graba la carga entera. Exporta la grabación y bórrala.
2. Sin usarla entre medias, conéctala a la entrada del medidor y a la salida algo que
   gaste, como un móvil o un portátil. Elige un CSV EVERY sin AUTO y empieza a mano con
   izquierda + derecha.
3. Deja que se apague sola. Puedes cambiar de aparato o hacerlo en varios ratos sin parar
   la grabación, pero no conectes nada que no sea de la prueba.
4. Rendimiento = √(Wh que salen ÷ Wh que entran). Lo que guarda = √(entran × salen), en
   Wh. Para tenerlo en mAh, multiplica por 1000 y divide por el voltaje de la etiqueta.

- Por ejemplo, una de 5.000 mAh a 7,2 V, que son 36 Wh, pidió 33,2 y dio 24,1. Sale un
  85 % y guarda 28,3 Wh: 3.930 mAh, un 79 % de la etiqueta.
- La cuenta supone que pierde lo mismo al cargar que al descargar, y eso no se puede saber
  desde fuera. En ese ejemplo, si no fuera así, serían entre 3.800 y 4.250 mAh.
- Usa aparatos que solo consuman. Con otra batería externa y un cable USB-C a C puede que
  cargue la que no toca, y el Excel guarda la corriente sin signo: sumaría igual.
- Con mucha potencia da algo menos. Para comparar con el tiempo, descárgala siempre igual.
- Casi todas guardan una reserva al marcar 0 %, así que lo que falta no es solo desgaste.

Funciona en un medidor real. El ejemplo es de una batería medida así.

## Aprovechar toda la memoria de la grabación

La grabación usa cinco bloques de memoria. Si alguno tiene datos que no son suyos, el
medidor no lo toca y la grabación dura menos: con uno ocupado, a 3 s caben 3 h 24 min en
vez de 4 h 15 min.

- **El tiempo real.** En SETTINGS, al editar CSV EVERY, la última línea descuenta ahora
  los bloques ocupados.
- **FREE MEMORY.** Vacía esos bloques. En GRAPH, abre la grabación guardada con **OK + ←**,
  mantén OK medio segundo y elige FREE MEMORY con las flechas. Pulsa OK y luego mantenlo
  dos segundos, hasta que se llene la barra. BACK, una flecha o soltar antes cancelan. Al
  acabar sale MEMORY FREED.

- FREE MEMORY solo aparece si hay algún bloque ocupado, y debajo pone cuántos. También
  sale sin ninguna grabación guardada.
- No borra tu grabación, ni los ajustes, ni la calibración, ni la energía acumulada.
- El medidor no sabe qué hay en esos bloques. Pueden ser registros de la versión completa
  (Charging Logs) o una escritura que se cortó. No se pueden recuperar: si has usado la
  versión completa y quieres esos registros, expórtalos antes con ella.
- Si está grabando, primero hay que parar con izquierda + derecha.

Funciona en un medidor real, que tenía un bloque ocupado.

## Comparar cables

La página CABLE mide cuánto cae la tensión al subir la corriente y lo da en miliohmios
(mOhm). Cuanto menos, mejor. Está en STATS: pulsa OK y luego ←.

1. Pon el cable que quieras probar **entre el cargador y el medidor**. El que va del
   medidor al móvil no cuenta: el medidor no puede ver lo que pierde.
2. Conecta el móvil, mejor con poca batería, y espera unos segundos a que suba la
   corriente. No hace falta tener la página abierta: mide desde que se enciende.
3. Con tu mejor cable, mantén OK medio segundo para guardarlo. Queda en Saved y se
   conserva al apagar.
4. Cambia de cable y repite con el mismo cargador y el mismo móvil. Compara la primera
   línea con Saved.

- El valor incluye el cargador y los conectores, así que no es la resistencia exacta del
  cable. La diferencia con Saved sí se debe al cable, pero si es de menos de 10 mOhm no
  dice nada: el mismo cable ya varía eso de una vez a otra.
- At 3A dice cuánto caería la tensión a 3 A. Con 100 mOhm son 0,3 V, y 0,9 W que se
  pierden en calor.
- Load es la corriente más baja y la más alta que ha visto, y Fit, lo bien que encajan
  las lecturas. Con una carga normal ronda el 99 %.
- VARY LOAD: la corriente tiene que cambiar al menos 0,3 A. Desconecta el móvil y vuelve
  a conectarlo, o enciende y apaga su pantalla: muchos cambian entonces la corriente.
- UNCLEAR: la tensión no baja en proporción a la corriente. Si Fit se queda en 0.0%, el
  cargador sube la tensión con la carga, para compensar el cable. Si es más alto, la
  tensión se mueve por su cuenta, como con PPS. Prueba con otro cargador o con otro móvil.
- Si un cable sale mal, desenchúfalo, vuelve a enchufarlo y repite: también cuenta un
  conector sucio o flojo.
- Sirve cualquier voltaje, mientras sea fijo. Empieza de nuevo cuando el cargador cambia,
  por ejemplo de 5 a 9 V o a 20 V.

Funciona en un medidor real. Al cargar una batería externa a 20 V salió UNCLEAR porque
ese cargador compensa la tensión con la carga.

## Resumen en pantalla y salir de la exportación con BACK

**Resumen.** En GRAPH, abre la grabación guardada con **OK + ←** y mantén OK medio
segundo. La primera opción es ahora SUMMARY: enseña la duración, la carga en mAh, la
energía en Wh, y el máximo y la media de tensión, corriente y potencia.

- Desde esta versión enseña también Battery, la capacidad estimada de la batería.
- Son los mismos cálculos que la hoja Resumen del Excel, sacados de las filas
  guardadas. Aquí van con menos decimales y sin redondear el último.
- OK o BACK vuelven a las opciones. No cambia ni borra nada.
- Si está grabando, primero hay que parar con izquierda + derecha.

**Salir con BACK.** Cuando acabes de copiar, expulsa la unidad en el ordenador y pulsa
BACK. Sale RESTARTING y el medidor vuelve a medir sin desenchufarlo.

- Con un ordenador que use PD puede tardar unos segundos, con un corte de corriente.
- Si se queda en RESTARTING, desenchúfalo y vuelve a enchufarlo.
- Sirve también si exportaste con botones al enchufar.

Funciona en un medidor real.

## Exportar y borrar la grabación desde el medidor

En GRAPH, mantén **OK + ←** para abrir la grabación guardada y luego mantén OK medio
segundo. Salen las opciones: las flechas eligen y OK abre. Exportar y borrar piden
después mantener OK dos segundos, hasta que se llene la barra. BACK, una flecha o soltar
antes de tiempo cancelan. Funciona con el interruptor en ON y en OFF.

**EXPORT TO PC**

- Conecta el medidor al ordenador con un cable de datos y deja la salida vacía. En ON
  debe servir también un cable USB-C a C. En OFF hace falta uno que dé 5 V siempre, por
  ejemplo de USB-A a C.
- Al aceptar sale RESTARTING TO USB. El medidor se reinicia, a veces con un corte de
  un par de segundos, y aparece en el ordenador la unidad KWS CSV con MEDIDAS.CSV y
  MEDIDAS.xlsx.
- Mientras exporta no mide. Para volver, expulsa la unidad y pulsa BACK.
- Al reiniciar se pierde lo mismo que al desenchufarlo: la curva en directo y los
  totales que no estén guardados.
- Si se queda en RESTARTING TO USB, desenchufa y vuelve a enchufar al ordenador: al
  encender exporta. BACK lo cancela.
- CSV BLOCKED indica que no hay 5 V.

**ERASE**

- Al terminar sale RECORDING ERASED y ya puedes grabar otra. No se puede deshacer.
- Solo borra la grabación. Los ajustes, los totales de ENERGY y la curva en directo se
  conservan.
- Con CSV EVERY en AUTO, la siguiente grabación empieza con la próxima carga que
  conectes, no con la que ya esté en marcha.
- Si sale ERASE FAILED, puede quedar una parte. Repite el borrado.

Si está grabando, primero hay que parar con izquierda + derecha. Las formas anteriores,
con botones al enchufar y el interruptor en OFF, siguen igual.

Funciona en un medidor real.

## Aviso de sensor parado

- Si falla la comunicación con el sensor de tensión y corriente, el medidor la cierra y
  no vuelve a medir hasta quedarse sin alimentación. Antes solo se notaba en que no
  salían V ni A y en el punto rojo.
- Ahora sale una franja roja, SENSOR STOPPED - REPLUG, y la pantalla recupera el brillo.
  En Overview se queda fija. En las demás páginas sale 3 s de cada 10, para no tapar la
  ayuda de los botones. No sale mientras editas un ajuste.
- Mientras tanto no hay mAh, avisos de límite ni filas nuevas en el CSV. RIPPLE sigue
  funcionando, porque usa otra entrada.
- Para recuperarlo, quita toda la alimentación unos segundos y vuelve a conectar. Se
  pierden los datos de esta sesión que no estén guardados. Si se repite, haz antes una
  foto de la parte de INFO > SYSTEM que empieza por I2C FAULT o BUS LATCHED.
- Solo avisa: no cambia cuándo se cierra el sensor.

Funciona en un medidor real. La franja en sí solo se ha visto en el ordenador, porque el
fallo no se puede provocar.

## Grabación automática del CSV

- En SETTINGS, la fila CSV EVERY tiene cuatro valores más: AUTO 1s, AUTO 3s, AUTO 10s
  y AUTO 30s. Con ellos la grabación empieza y para sola. De fábrica está apagada, y lo
  que elijas se conserva al apagar.
- Empieza tras 5 s seguidos de consumo, 40 mA o más con los ajustes de fábrica. Esos
  primeros segundos no se guardan.
- Para cuando el consumo baja de End below durante Low for, los mismos ajustes de STATS
  que usa el aviso de fin de carga: 30 mA y 60 s de fábrica. Ese último rato sí queda
  grabado.
- Si tu móvil sigue pidiendo más de 30 mA al estar lleno, sube End below. Si hace pausas
  de más de un minuto, sube Low for. Con End below en OFF no puede funcionar, y la última
  línea de SETTINGS lo avisa.
- **Nunca borra ni sustituye una grabación.** Si ya hay una guardada, al conectar algo
  sale CSV SAVED - EXPORT FIRST y no graba.
- Izquierda + derecha sigue funcionando. Lo que empiezas a mano no lo para, y lo que
  paras a mano no lo vuelve a empezar con la misma carga.
- Si el medidor se apaga o se reinicia a media carga, la grabación sigue al volver la
  corriente y el consumo.
- Una versión anterior ignora este ajuste y conserva los demás.

Funciona en un medidor real.

## Resumen en el Excel

- MEDIDAS.xlsx se abre por la hoja Resumen: duración, carga en mAh, energía en Wh,
  y el máximo y la media de tensión, corriente y potencia. Debajo están los
  gráficos, con uno nuevo de la carga acumulada.
- La tabla completa está en la hoja Medidas, con una columna más: los mAh que se
  llevan en cada fila.
- Todo sale de las filas guardadas. Los máximos son de esas filas, que son medias de
  su intervalo: un pico corto puede ser más alto. MIN/MAX sí lo recoge.
- Si el sensor deja de dar lecturas un rato, ese tiempo cuenta en la duración pero no
  suma carga ni energía.
- Sirve también para las grabaciones ya guardadas. El CSV no cambia.

Funciona en un medidor real.

## Excel con gráficos

- Al exportar por USB, junto a MEDIDAS.CSV aparece MEDIDAS.xlsx: la misma tabla y
  gráficos ya hechos de tensión, corriente y potencia según el tiempo.
- Es solo otra forma de leer la grabación. El CSV no cambia, grabar funciona igual
  y no se guarda nada más en el medidor: el archivo se genera mientras el PC lo lee.
- Sirve también para las grabaciones ya guardadas.
- Una grabación llena ocupa unos 790 KB. Copia el archivo al PC antes de abrirlo: la
  unidad es de solo lectura.
- Con una sola fila los gráficos salen vacíos: hacen falta dos para trazar una línea.
  Sin datos solo aparece el CSV.

Funciona en un medidor real, con Excel 16.

## Avisos de límite

- En STATS, la página LIMITS fija un máximo de tensión, corriente y potencia. De
  fábrica están en OFF. Entra en STATS, pulsa OK y luego derecha cinco veces.
  OK avanza de fila, las flechas cambian el valor y BACK sale. Se guardan al
  salir de la edición.
- Max volts admite 5,3, 5,5, 9,5, 12,6, 15,8, 21 y 29 V. Max amps, de 0,5 a 4 A de
  medio en medio, 5 y 6 A. Max watts, 5, 10, 15, 20, 25, 30, 45, 60, 65, 100 y
  140 W.
- Al superar un límite sale una franja roja con el límite y el valor más alto, por
  ejemplo OVER 5.5V  PEAK 5.620V, y la pantalla recupera el brillo. En Overview,
  GRAPH en directo y STATS sigue hasta 5 s después de la última lectura por
  encima. En las demás páginas dura 5 s, para no tapar la ayuda de los botones.
  No sale mientras editas un ajuste.
- **Solo avisa. No corta la salida ni cambia el contrato PD.**
- EVENTS guarda cada aviso como OVER V, OVER A u OVER W, con el límite y el valor
  más alto. Hacen falta 2 s sin superar el límite para que cuente uno nuevo.
- Compara las lecturas promediadas, unas 10 por segundo. Un pico más corto puede no
  avisar, aunque MIN/MAX sí lo recoge.

Funciona en un medidor real.

## Intervalo del CSV a elegir

- En SETTINGS, la fila CSV EVERY elige cada cuánto guarda una fila el CSV: 1, 3,
  10 o 30 s. De fábrica sigue en 3 s. Se conserva al apagar.
- Con los cinco sectores libres caben 1 h 25 min, 4 h 15 min, 14 h 12 min o
  42 h 37 min. Al editar, la última línea indica lo que cabe de verdad.
- Cada fila es la media de todas las lecturas de su intervalo. El cambio vale para
  la siguiente grabación: la que está en marcha sigue con el suyo.
- Tiempo_s tiene ahora seis cifras, porque 42 h no caben en cinco. Las sesiones ya
  guardadas se leen igual.
- Exporta y borra las grabaciones de más de 18 h antes de volver a una versión
  anterior: esa versión las lee, pero el tiempo vuelve a empezar cada 18 h.

Funciona en un medidor real. Las grabaciones de más de 18 h solo se han comprobado
en el ordenador.

## Ajustes de STATS guardados

- Los ajustes de STATS (End below, Low for, Pause timer, Power over y Dim after)
  y NIGHT se conservan al apagar y también cuando un escaneo PD reinicia el
  medidor. Al instalar esta versión empiezan con los valores de siempre.
- Se guardan al cerrar la edición, con BACK o con OK tras la última fila. NIGHT
  se guarda en cuanto lo cambias. Solo se escribe en flash si algo cambia.
- Dim after tiene un segundo valor, Dim to: el brillo al que baja la pantalla,
  20, 10 o 5 %.
- Los eventos, los extremos y las medias de la sesión siguen solo en RAM.
- Una versión anterior ignora estos ajustes y conserva todos los demás.

Funciona en un medidor real.

## Brillo del 5 %

- BRIGHTNESS tiene un sexto nivel, del 5 %, por debajo del 20 %. El brillo que
  ya tenías guardado no cambia al actualizar.
- Con ese nivel, ni Dim after ni NIGHT suben el brillo: la pantalla sigue al 5 %.
- Si vas a volver a una versión anterior, elige antes otro nivel. Las versiones
  sin este nivel no entienden ese ajuste y usan uno guardado antes.
- La luz de la pantalla se enciende y apaga casi cuatro veces más rápido, unas
  470 o 590 veces por segundo según el reloj del chip. Antes eran 125 o 156.
  Así se nota menos el parpadeo con poco brillo. Los porcentajes no cambian.

El nivel del 5 % y la frecuencia nueva funcionan en un medidor real.

## Sensor más rápido

- El sensor de tensión y corriente da un resultado cada 35 ms, en lugar de
  cada 141 ms. Según los cálculos, el medidor aprovecha unos 28 por segundo,
  y unos 21 con la gráfica de 10s en pantalla. Antes eran 7.
- La gráfica, los picos, DIPS, MIN/MAX, ENERGY y el CSV usan todas esas
  lecturas. Se ven caídas y picos más breves, y los máximos pueden salir algo
  más altos que antes con la misma carga.
- Las cifras de la pantalla, la calibración, STABILITY y el aviso de carga
  completa usan la media de las cuatro últimas, unas 10 veces por segundo.
  Así se leen igual de estables que antes.
- Un transitorio de menos de 35 ms se sigue atenuando.

Comprobado solo en el ordenador, sin probar en un medidor.

## Revisión de EVENTS y CSV Lite

- El CSV guarda la media de todas las lecturas de cada intervalo de 3 s.
  Antes guardaba una lectura suelta y podía perder los consumos a pulsos.
  La primera fila sigue siendo la primera lectura. El formato no cambia y
  las sesiones ya guardadas se leen igual.
- Si la grabación está activa y dejan de llegar lecturas durante más de un
  segundo, REC pasa a NO DATA en amarillo, y la marca roja del resto de
  pantallas también se vuelve amarilla. En ese estado no se guarda nada.
- En EVENTS, un evento nuevo ya no sustituye al que estás mirando. Solo
  cambia su posición en el contador.
- Una caída (DIP) guarda la lectura más baja y su hora, no la primera. Reading
  muestra también la lectura anterior, por ejemplo 5.000 > 3.700V.
- Al final de INFO > SYSTEM, BUILD indica el commit exacto del firmware. Un
  signo + al final avisa de que se compiló con cambios sin confirmar.

Comprobado solo en el ordenador, sin probar en un medidor.

## ANALYTICS · ampliación de COMPACT

BUILD, al final de INFO > SYSTEM, indica el commit de esta versión. Compila la
aplicación con `cargo fw-lab --locked` y el segundo instalador USB con
`--features instruments,usb-install`. Usa la misma identidad de fabricante
en la compilación del instalador y del flasheador. Las pruebas específicas
de estas pantallas se ejecutan con `--features instruments`.

### Medición entre cursores

1. En GRAPH selecciona POWER para estimar energía, CURRENT para carga o
   VOLTAGE para voltaje medio. También sirven ZOOM y DETAIL.
2. Pulsa OK para abrir el selector. Dentro del selector mantén OK para
   congelar la curva y activar A. Mantener OK en directo borra la gráfica.
3. Mueve A con las flechas. Pulsa OK, mueve B y mantén OK con B activo.
   A/B EST muestra el intervalo, el tiempo con datos, la media y, en
   potencia o corriente, la estimación en mWh o mAh.
4. Las flechas ajustan B. BACK o una pulsación larga de OK vuelve a la
   misma gráfica congelada. El OK corto conserva la salida habitual.
   También se puede abrir el resumen desde el cursor B de HIST.

La media pondera cada valor por el tiempo desde su marca hasta la siguiente
y excluye los intervalos vacíos. El orden de A y B es indiferente.
Por ejemplo, 6 W durante 30 s equivalen a 50 mWh. Si los cursores coinciden
o no hay tiempo válido aparecen guiones. Los valores provienen de la curva.
Los máximos de 200 ms y los bloques antiguos de hasta 30 s pueden elevar la
estimación. Las pausas dentro de un bloque agregado pueden quedar ocultas.
Para medir la energía total usa ENERGY, que integra las lecturas originales.

### Más páginas en STATS

Pulsa OK en STATS para entrar en DIPS. Cada toque de izquierda abre la
siguiente página de esta lista. La primera es CABLE, que se explica en Comparar
cables, al principio.

1. NIGHT. OK activa o desactiva colores cálidos y brillo del 10 %. Si
   Dim after está activado, al cumplirse el plazo se reduce al 5 %.
   Al salir del modo nocturno vuelve el brillo configurado. NIGHT se
   conserva al apagar. El tono se aplica a todas las páginas normales.
2. STABILITY. Media de tensión, desviación estándar de población en mV,
   coeficiente de variación en porcentaje y diferencia entre máximo y
   mínimo. Incluye los cambios de tensión negociados durante la sesión.
   CV significa coeficiente de variación en esta página. Se calcula como
   100 por la desviación dividida por la media. Con media cero aparece --.
3. MIN/MAX. OK alterna potencia, tensión y corriente absoluta. Uptime usa
   segundos desde el encendido y conserva el primer instante de cada extremo.
4. LIMITS. Avisa al superar un máximo de tensión, corriente o potencia. Se explica
   en Avisos de límite, al principio.

STABILITY cuenta las lecturas promediadas, unas 10 por segundo. MIN/MAX
cuenta además cada lectura rápida del sensor. Para una prueba a tensión estable,
mantén OK en SESSION o ENERGY dentro de STATS tras la negociación. Esto
reinicia también EVENTS pero conserva la gráfica, los acumulados de la
pestaña principal ENERGY y el CSV.

### Posibles interrupciones en EVENTS

PAUSE? aparece al recuperarse la corriente. Se requiere al menos 1 s a
100 mA o más, una bajada brusca a 30 mA o menos y el retorno a 100 mA o
más entre 0,2 y 10 s después. Uptime marca el comienzo y Duration mide
hasta la recuperación. Una lectura inválida o un hueco de más de 500 ms
cancela la detección. Puede ser una pausa normal del dispositivo. No
prueba una desconexión física. Si se apaga el medidor, el evento no se
puede registrar. Estas funciones usan RAM y no añaden escrituras en flash.

## COMPACT · revisión de DETAIL

Se mantienen los botones, las escalas, el muestreo y el formato de los
registros. En la versión anterior, INFO > SYSTEM mostraba COMPACT.

- EVENTS abre el intervalo que contiene la hora del suceso. Antes, un
  pico registrado a los 28,95 s podía enviar el cursor a los 29,00 s.
  Ahora elige el intervalo que comienza a los 28,80 s. Si el bloque ha
  caducado, muestra EXPIRED. Las lecturas antiguas siguen agrupándose
  con la resolución de AUTO. El máximo de un intervalo y el valor de un
  evento pueden ser distintos.
- AUTO deja de recorrer los huecos a la izquierda del comienzo de la sesión.
  Los huecos internos siguen cortando la línea. En HIST y con los cursores
  se lee directamente la copia congelada. El relleno de la gráfica y de
  la cuadrícula se recorta una sola vez por rectángulo.
- Los botones consultan las señales necesarias en una sola lectura protegida.
  Se mantiene el sondeo cada 10 ms y el comportamiento de OFF/PASS y ON/SINK.
  No cambia la negociación de protocolos.

Antes de actualizar, exporta el CSV que quieras conservar y guarda tu
firmware anterior. La verificación en el ordenador no incluye una prueba
de latencia, consumo o funcionamiento con un medidor real.

## DETAIL · vista en directo de los últimos 10, 30 o 60 segundos

En GRAPH, con POWER seleccionado, pulsa OK una vez y luego la flecha
izquierda para entrar en W-DETAIL. Si sigues pulsando izquierda, verás
A-DETAIL y V-DETAIL. Cada vista amplía el tramo más reciente y adapta
la altura de la curva al mínimo y al máximo de ese tramo.

1. Desde el selector de magnitud pulsa OK para seleccionar el tiempo.
2. Usa las flechas para elegir 10s, 30s o 60s. La primera vez empieza en
   60s. Pulsa OK de nuevo para ocultar el selector.
3. Para volver desde W-DETAIL en directo a POWER, pulsa OK y derecha.
   BACK cierra el selector. Se recupera el tiempo anterior de la vista
   normal, incluido AUTO si estaba seleccionado.

Las tres vistas DETAIL comparten la última duración elegida hasta apagar
el medidor. El selector de tiempo normal se mantiene independiente.

Cada división horizontal representa 1, 3 o 6 segundos, respectivamente.
El medidor guarda el máximo de cada magnitud en intervalos de 200 ms.
Las ventanas contienen hasta 50, 150 o 300 puntos. La vista convencional
de 1min usa medias de un segundo. En DETAIL, la parte izquierda permanece
vacía mientras se reúne la primera ventana. Si hay un pico grande, la
escala se adapta de nuevo cuando ese pico sale por la izquierda.

Para comparar dos puntos, mantén OK dentro del selector. En la gráfica
en directo, OK + derecha abre HIST y OK + izquierda abre el CSV guardado.
Los cambios de vista conservan el historial, los eventos y el estado de
grabación. Mantener OK solo en directo sigue borrando el historial.

Prueba rápida con una carga que tarda en arrancar. Deja unos segundos
sin consumo, conecta la carga y espera a que se estabilice. Cambia de
POWER a W-DETAIL con 10s. Tras diez segundos de consumo estable, las
pequeñas oscilaciones ocuparán más altura. Al volver a POWER con AUTO
podrás ver también el inicio de la carga.

## INSTRUMENTS · versión de prueba sobre CHARGER REFRESH

Esta variante usa PD-only y conserva la exportación CSV. Las siete mejoras
se activan juntas al compilar con cargo fw-lab --locked. Si preparas los
instaladores por separado, usa --features instruments para el normal y
--features instruments,usb-install para el USB. Usa la misma identidad
KWS_INSTALLER_MANUFACTURER al compilar el instalador USB y el flasheador.

### Aviso de posible fin de carga

La salida USB permanece alimentada en todo momento. El firmware no abre
VBUS ni cambia el contrato PD al detectar consumo bajo. Desenchufar la
carga, pasar a reposo o interrumpir temporalmente la carga pueden generar
el mismo aviso. El medidor no conoce el porcentaje de la batería.

En OFF/PASS y con una carga normal, comprueba los siguientes pasos.

1. Abre STATS, pulsa OK y luego derecha. En SESSION, WAIT cambia a ARMED
   después de 5 s a 40 mA o más con los ajustes iniciales.
2. Al bajar de 30 mA empieza la cuenta de 60 s. Una lectura de 30 mA o
   más, una lectura inválida o un hueco de más de 500 ms la interrumpen.
   Arrancar con 22 mA constantes no basta para activar el aviso.
3. Al terminar la cuenta, SESSION muestra DONE? y EVENTS guarda el evento.
   OVERVIEW muestra CHARGE COMPLETE? y la gráfica en directo avisa unos
   segundos. Si el consumo se recupera hasta el umbral de rearme durante
   5 s, se retira el aviso y aparece RESUME en el registro.

Para cambiar los ajustes, entra en STATS, pulsa OK y luego derecha cuatro
veces. Pulsa OK para editar y avanzar de fila, usa las flechas para cambiar
el valor y BACK para salir de la edición. Los cambios se aplican al momento
y se guardan en flash al salir de la edición.

- End below admite OFF y 10, 20, 30, 50, 100 o 200 mA. El margen para
  armar o reanudar es el mayor entre 10 mA y el 25 % entero del umbral.
- Low for admite 15, 30, 60, 120 o 300 s. Cambiar el umbral o el tiempo
  reinicia la detección. Para una prueba rápida puedes elegir 15 s.
- Pause timer está en NO de fábrica. YES pausa el cronómetro de ENERGY
  mientras esté activo el aviso. La energía, la carga acumulada, la curva,
  la medición y el CSV siguen contabilizándose.
- Power over fija el umbral del porcentaje de tiempo, inicialmente 5 W.
  Al cambiarlo se reinicia únicamente ese porcentaje.
- Dim after baja el brillo al 20 % tras 120 s. Se puede desactivar o elegir
  30, 60, 120, 300 o 600 s. Con un OK más, la misma fila pasa a Dim to y
  permite bajar al 20, 10 o 5 %. Si el brillo ya es menor, no cambia. Una
  tecla recupera el brillo y conserva su función habitual. El aviso también
  recupera el brillo.

### STATS y eventos

Desde STATS pulsa OK y usa las flechas para recorrer DIPS, SESSION,
ENERGY, EVENTS y los ajustes anteriores. BACK regresa. Mantener OK en
SESSION o ENERGY dentro de STATS reinicia esta sesión y sus eventos.
Los acumulados de la pestaña principal ENERGY y el CSV son independientes.
En DIPS la pulsación larga reinicia solo el detector de caídas.

- SESSION muestra la media de potencia ponderada por tiempo, segundos
  activos y en reposo y porcentaje de tiempo sobre el umbral. El tiempo
  activo exige que ambas lecturas alcancen End below, o 1 mA si está en OFF.
- ENERGY muestra mWh de sesión, minuto en curso y tres minutos previos.
  Los intervalos parten de la primera muestra. Los huecos sin datos no
  se interpolan. Estas estadísticas usan lecturas válidas de la sesión.
- EVENTS guarda en RAM los últimos 16 eventos. Incluye caídas de tensión,
  saltos de corriente de al menos 100 mA hasta más de 100 mA agrupados en
  1,5 s, cambios de tensión de al menos 0,75 V estables unos 300 ms,
  límites superados, posible fin de carga y reanudación. Uptime es el tiempo desde el arranque.
  Pulsa OK, izquierda para ver eventos anteriores o derecha para volver a
  los recientes. Con AUTO, otro OK abre la curva congelada de V o A con el
  cursor A cerca del suceso. El histórico pierde resolución con el tiempo.
  EXPIRED indica que no se conserva un punto utilizable. BACK sale.

### GRAPH, RIPPLE y SYSTEM

- GRAPH añade A-ZOOM y W-ZOOM tras CURRENT. Los límites verticales se
  expresan en mA o mW. La ampliación es visual y no cambia el muestreo.
- En RIPPLE, OK recorre tiempo, escala, RUN/HOLD, flanco, nivel y SINGLE.
  Usa las flechas para seleccionar AUTO, RISE o FALL. El nivel es relativo
  a la media de la captura, de -500 a +500 mV en pasos de 5 mV. Al moverlo
  en AUTO pasa a RISE. En SINGLE pulsa derecha para armar o rearmar, e
  izquierda para volver al directo. SHOT congela la primera captura con
  disparo válido. El disparo manual necesita la referencia del ADC. Solo
  detecta cruces dentro de cada captura y puede omitir pulsos entre ellas.
- Al final de INFO > SYSTEM, INSTRUMENTS indica MHz, segundos desde el
  arranque, FPS de la vista actual, RAM estática con el framebuffer,
  flash de aplicación sin comprimir y el commit (BUILD). KEY-FRAME mide
  desde que cambia el botón (al pulsar o, si actúa al soltar, al soltarlo)
  hasta que termina de enviarse a la pantalla lo que provoca. Incluye el
  filtro de rebotes, así que no es comparable con el de versiones anteriores,
  que empezaba a contar después. Tiene unos 10 ms de margen.
  BUTTON GAP y RESET siguen en sus secciones habituales.

## PD-only

La imagen PD-only se compila con `cargo fw-pd --locked`. Para compilar la versión
con todos los protocolos sigue disponible `cargo fw --locked`. Si compilas los
dos instaladores por separado, añade `--features pd-only` al normal y
`--features pd-only,usb-install` al instalador USB. El empaquetador elige el
formato que cabe en la imagen. Consulta [la guía de instalación](docs/flashing.md).

En ON/SINK y con la salida libre, TRIGGER recorre PD PROFILES, PPS y AVS.
CHARGER muestra los perfiles y sus vatios. OFF/PASS conserva la escucha PD y
bloquea los disparadores. Usa las pruebas activas solo con la salida libre.

- Con una oferta PD recibida, mantén OK medio segundo en CHARGER para
  reiniciar el escaneo PD, incluida la consulta EPR cuando corresponda.
  Suelta los botones tras cada escaneo. La pantalla vuelve a CAPABILITIES
  y puedes cambiar de pestaña con las flechas. OK corto permite desplazarte.
- Para la prueba especial de 5 A, enchufa directamente el macho del medidor
  al cargador y mantén OK + izquierda medio segundo en CHARGER. El medidor
  anuncia una identidad de cable de 5 A manteniendo el contrato de 5 V.
  No mide la capacidad de un cable externo ni aplica una carga de 5 A.
  La oferta puede mostrar perfiles distintos de los del escaneo normal.
- Si CHARGER muestra `PD RESET FAILED`, el cargador no reinició la tensión y el
  escaneo o la prueba de 5 A no ha empezado. `NO DROP` indica que no bajó de
  0,8 V y `NO 5V` que no volvió a 5 V, con la tensión medida. La petición queda
  guardada. Quita la carga, desenchufa el medidor, espera a que se apague y
  vuelve a conectarlo al mismo puerto. Continúa solo al encenderse. El detalle
  sigue en INFO > PD SESSION. Comprobado en el ordenador, no en un medidor.
- En 5A TEST, la navegación queda limitada a esa pantalla. BACK termina la
  prueba y reinicia al resumen. OK largo inicia un escaneo PD normal y vuelve
  a CHARGER. La prueba nunca se encadena con el siguiente escaneo.

Se omiten las pruebas y la identificación de QC 2.0, QC 3.0, SCP, FCP y AFC.
LINES sigue midiendo D+, D−, CC1 y CC2. Se conservan las indicaciones básicas
de USB-C y de divisores resistivos. Si el medidor se perdió la negociación,
la tensión por sí sola ya no se etiqueta como PD. La carga conectada puede
seguir negociando por su cuenta. Al arrancar se ignoran los modos QC y
resultados antiguos sin cambiar el formato de los ajustes.

Pruebas específicas de esta variante

```powershell
cargo test --locked -p firmware-core --features pd-only --lib --tests
cargo test --locked -p log-viewer --features pd-only --lib --example screens
```

## Versiones

La versión predeterminada es Lite. Mantiene las gráficas de tres horas, ENERGY MEMORY,
PD Sniff en directo y la instalación por USB. Incluye CSV Lite para una sesión.
La versión completa conserva las sesiones múltiples, los eventos PD, las
capturas de pantalla y la unidad USB CHARGE LOG.

Para compilar Lite usa `cargo fw --locked`. Para recuperar la versión completa
usa `cargo fw --locked --features charging-logs`. El instalador USB sigue
usando la opción independiente `usb-install` en ambos casos.

## Respuesta de los botones en GRAPH

La gráfica agrupa el relleno por columna y conserva cada transición de la
línea. Pulsar una flecha ya no provoca por sí solo un redibujado antes de
soltarla. No se han cambiado la cadencia de muestreo ni los atajos.

Para probarlo, deja AUTO en directo al menos 10 minutos. Pulsa OK una vez
y cambia de curva con toques cortos separados. Desde POWER, la flecha
izquierda debe mostrar CURRENT y la derecha debe volver a POWER. Hacia la
derecha, la secuencia es POWER, VOLTAGE, ZOOM, CURRENT y POWER.

## Respuesta rápida de los botones en INSTRUMENTS

- Las flechas actúan al pulsar, unos 40 ms después del contacto, y no al
  soltar. Mantenerlas pulsadas sigue repitiendo donde ya lo hacía.
- Siguen actuando al soltar OK, los selectores de PD, PPS y AVS, el giro de
  pantalla y las flechas con una captura de RIPPLE congelada o en SINGLE.
- Las combinaciones no cambian. Si la flecha llega antes que el otro botón,
  puedes ver la página moverse un momento: vuelve sola a donde estaba.
- Los botones se leen cada 10 ms aunque la pantalla esté dibujando, y la
  pantalla se actualiza en cuanto cambia algo.

En INFO > SYSTEM, BUTTON GAP debería quedarse cerca de 10 ms y KEY-FRAME indica
el retraso de la última tecla. Falta medirlo en un medidor real.

## Si una sesión PD termina con un fallo

Antes, si el chip PD quedaba en un estado dudoso, el medidor cerraba el bus:
punto rojo, sin valores y `BUS LATCHED  NO I2C ERR` hasta quitarle la
alimentación. Ahora, en modo ON/SINK, reinicia el chip y comprueba todos sus
registros. Si son correctos, sigue midiendo. El bus solo se cierra si falla una
transferencia o esa comprobación.

- PD queda parado hasta volver a conectar el cargador. INFO > PD SESSION
  conserva el código del fallo en `ERR:`. En la prueba de 5 A, BACK
  reinicia el medidor sin desenchufarlo.
- En ON/SINK, el chip se reinicia también en cada arranque. Puede conservar
  sus registros tras un corte tan corto que solo reinicia el medidor.
- El cargador deja de recibir respuestas del medidor, así que puede cortar la
  salida un momento y volver a 5 V por su cuenta.
- En OFF/PASS el chip no se reinicia, porque volvería a conectar las
  resistencias Rd del medidor junto a las del dispositivo. Ahí un estado dudoso
  sigue cerrando el bus.

Comprobado con un chip simulado, no con un medidor real.

## Motor PD de pd-stack-rs

Esta rama cambia el motor PD por el de kralonur, `pd-stack-rs`, con sus cinco
arreglos posteriores. Los menús y las páginas son los mismos.

- Tras un error de línea en la prueba de 5 A, PD sigue funcionando.
- Si el cargador no baja la tensión tras un reinicio pero vuelve a ofrecer PD,
  un escaneo guardado continúa sin desenchufar.
- CHARGER muestra `PD STOPPED, ERROR xxxx` si PD se para antes de la primera
  oferta. La lista de códigos de [la guía](docs/meter-guide.md) es más corta.
- OFF/PASS conserva el arranque y la escucha de esta variante.
- PD-only ya no cabe en un solo paso: se instala en dos, como Lite e INSTRUMENTS.

No está probado en un medidor real. Los tests lo usan contra un cargador y un
cable simulados.

## Potencia por perfil de carga

En INFO, abre CHARGER y busca CAPABILITIES. Pulsa OK para desplazarte con
las flechas. La última columna indica los vatios máximos de cada perfil,
redondeados a dos decimales. El consumo instantáneo se consulta en Overview.
En PASS también se ven en CHARGER OFFER si se captura la oferta.

- FIX y VAR usan la tensión máxima y la corriente anunciada.
- PPS usa la tensión máxima y la corriente del perfil. Si el cargador marca
  el perfil como limitado, se aplica también el límite SPR PDP. Cuando
  falta ese dato se muestra LIM.
- AVS compara la potencia de los tramos hasta 15 V y hasta 20 V. Por ejemplo,
  3/3.25A significa 3 A en el primer tramo y 3,25 A en el segundo.
- EAVS y BAT muestran la potencia declarada por el cargador.
- El asterisco identifica una oferta ampliada que requiere un cable de 5 A.

La pantalla es informativa. Los límites de solicitud del medidor se mantienen.

## Guía de atajos en el medidor (Lite)

Desde Overview, pulsa BACK hasta ver SETTINGS. Con BRIGHTNESS seleccionado,
pulsa ← una vez para saltar a SHORTCUTS y abre la guía con OK.

Las flechas recorren las diez páginas. OK avanza y BACK regresa a la fila
SHORTCUTS. Desde la primera página, ← lleva directamente a la última, con
los atajos de arranque. La guía muestra las teclas en azul y la acción en
blanco. Las combinaciones de botones están desactivadas mientras la lees.
Si ya estabas grabando, REC continúa.

Los atajos de GRAPH se usan en la pestaña en directo, sin abrir el selector.
La página de arranque se aplica solo al conectar el medidor al ordenador.
Con el medidor encendido, OK + → en GRAPH abre HIST. Al conectarlo al PC,
esa misma combinación abre la confirmación de borrado del CSV.

## Escala AUTO

GRAPH arranca en AUTO. Para usar una escala fija, pulsa OK dos veces,
selecciona el tiempo con las flechas y confirma con OK. AUTO está entre
3h y 10s. Cambiar de escala conserva los datos de la sesión.

AUTO aprovecha todo el ancho para la sesión desde la primera lectura o desde
el último reinicio de la gráfica. El tiempo incluye los huecos sin mediciones.
Cada cuadro horizontal representa una décima parte del intervalo mostrado.
Por ejemplo, con AUTO 5m cada cuadro abarca 30 segundos. Al alcanzar las
tres horas, la ventana avanza y muestra las últimas tres horas.

AUTO conserva un máximo por magnitud cada 200 ms en los últimos 60 s
y en la fracción de segundo en curso. Cada segundo pasa a su media cuando
sale entero de ese tramo. Hasta los 10 min de antigüedad se usan medias de
1 s. El tramo más antiguo conserva máximos de esas medias en bloques de
hasta 30 s. Un pico breve puede bajar al promediarse. En sesiones largas
varios puntos pueden compartir un píxel. Usa HISTORY para ampliar la zona.

Los cursores A/B congelan también la escala de tiempo. HISTORY se abre con
el menor intervalo fijo de al menos un minuto que cubra la sesión. BACK
vuelve a AUTO. Cambiar de escala conserva los datos y la grabación CSV.
Mantener OK en GRAPH en directo borra el historial de la gráfica y reinicia
su tiempo. La grabación CSV es independiente.

## HISTORY en GRAPH (Lite)

Con el medidor ya encendido, entra en GRAPH y mantén **OK + →** medio segundo.
La cabecera HIST muestra el valor seleccionado. La gráfica se congela mientras
continúan las mediciones y la grabación CSV si estaba activa. El tiempo negativo
se mide desde el punto más reciente de la captura. Si aún no hay datos, vuelve al
directo con BACK, espera unos segundos y entra de nuevo.

- **← / →** van al punto anterior o siguiente. Mantén pulsado para avanzar deprisa.
- **OK** amplía alrededor del punto elegido. El ciclo es 3 h, 2 h, 1 h, 30 min,
  10 min, 5 min, 2 min, 1 min y vuelta a 3 h. Desde 10 o 30 s se entra en 1 min.
- **OK largo dentro de HIST** abre A. Pulsa OK para colocar B, muévelo con
  las flechas y pulsa OK para volver a HIST en B. Desde el cursor A de una
  curva normal de 1 min o más también puedes mantener OK para abrir HIST.
- **BACK** vuelve al directo con la escala anterior.

En AUTO, el pie indica 200ms/pt en el tramo reciente. El resto de los
últimos 10 min conserva medias de 1 s. Antes quedan máximos de esas
medias por bloques de 30 s, hasta unas 3 h. Cada escalón antiguo muestra el
máximo del bloque. El tiempo marca su inicio. Ampliar no recupera los detalles
internos ni la duración de un pico. HISTORY consulta la RAM de esta sesión.

**Importante.** Mantener OK solo en GRAPH en directo borra el historial.
OK + → durante el arranque abre la confirmación de borrado del CSV.

## Ver la curva guardada (Lite)

1. Para conservar una sesión, mantén las dos flechas medio segundo en
   GRAPH en directo o en Overview. Comprueba que aparece REC en Overview
   o la marca roja en GRAPH. Repite el gesto en directo para parar.
2. Incluso después de un corte de corriente, enciende el medidor normalmente,
   ve a GRAPH en directo y mantén OK + ← medio segundo. La cabecera CSV
   identifica la vista guardada. Si aparece NO SAVED CSV no hay filas válidas.
3. Usa ← o → para cambiar entre potencia, voltaje y corriente. BACK u OK
   vuelve al directo con la misma magnitud y escala que antes.

El visor utiliza las mismas filas que el CSV de Excel, con una media por
intervalo y huecos si faltan muestras. Abajo indica el intervalo, por ejemplo
3s/pt. La apertura del visor no escribe en flash.
Las dos flechas juntas no cambian la grabación dentro del visor. Si estaba
activa, continúa hasta que la pares en directo, se llene o se corte la corriente.
Tras un corte se conservan las filas confirmadas. La última puede quedar
incompleta. La grabación no se reanuda sola ni se mezcla con la nueva sesión.
La curva con detalle de 200 ms solo existe en RAM y se pierde al apagar.

## CSV Lite

Mantén **← + →** medio segundo para grabar y repite para parar. Aparece REC
en rojo en Overview y una marca roja en el resto de pantallas. Se guarda la
primera lectura y después, cada 3 s o lo que indique CSV EVERY en SETTINGS, la
media de las lecturas desde la fila anterior. Los fallos de lectura pueden dejar saltos de tiempo. Si la
marca pasa a amarillo (NO DATA en Overview), no llegan lecturas y no se está
guardando nada. El fichero contiene segundos transcurridos, voltios,
magnitud de la corriente en amperios y vatios. La potencia se calcula al
exportar multiplicando las medias de tensión y corriente. El registro es independiente
de la escala y de los cursores de GRAPH.

Con los cinco sectores libres caben 5.115 filas: 4 h 15 min a 3 s. Los
sectores con datos anteriores se respetan y reducen la capacidad; FREE MEMORY los
vacía si tú lo pides. Al llenar el espacio se detiene la grabación. Una sesión guardada bloquea otra hasta
que la borres. Cada fila se verifica por separado. Tras perder alimentación
se pueden leer las filas completas y la grabación no se reanuda sola.

Lo más cómodo es exportar y borrar desde GRAPH, como explica «Exportar y borrar la
grabación desde el medidor». También se puede con botones al enchufar:

1. Detén la grabación y desconecta el medidor. Deja la salida vacía y pon
   OFF/PASS. Usa un cable de datos y un puerto USB de 5 V del ordenador.
2. Conecta manteniendo **← + →**. Copia MEDIDAS.CSV, o MEDIDAS.xlsx con gráficos,
   desde la unidad de solo lectura KWS CSV. Para abrir el CSV en Excel usa
   delimitador punto y coma y configuración regional de España. Expulsa la unidad
   y desconecta, o pulsa BACK para volver a medir.
3. Solo si ya tienes copia y quieres borrar la sesión, vuelve a conectar
   manteniendo **OK + →**. Suelta ambos botones y, al ver la pregunta,
   mantén OK solo dos segundos. BACK cancela. Espera a CSV CLEARED.

**BACK + OK** al conectar sigue siendo el arranque para instalar firmware.

## Pantalla

La interfaz usa siempre la letra grande y suaviza las cinco fuentes. Los textos largos conservan el ajuste automático para que quepan. La última fila de Settings es SHORTCUTS en Lite y CHARGING LOGS en la versión completa. El firmware ignora la preferencia de tamaño de versiones anteriores y conserva los demás ajustes.

Los textos pequeños usan la letra t0 de 12 px en negrita, de la misma familia que las de 14 y 16 px, con la «a» de dos pisos. Ocupa lo mismo que ProFont 12, la que usaba antes, por lo que todo cabe en el mismo sitio.

- Los listados de información muestran seis filas con letra de 16 px en negrita. Cada sección usa una sola letra, según su fila más larga: 14 px si pasa de 27 caracteres y 12 px a partir de 32. Pulsa OK para desplazarte y usa las flechas. En CHARGER no mantengas OK para hacer scroll, una pulsación larga inicia un escaneo.
- Se amplían las filas de ajustes y los campos cortos de corriente y potencia de los selectores. También crecen los rangos PPS, AVS y QC 3.0, la salida de esos selectores y las ayudas que tienen espacio. Las ayudas inferiores tienen como máximo 28 caracteres para verse con letra de 16 px. Solo las tres de los ajustes de RIPPLE, que indican el ajuste siguiente y el reinicio, usan 14 px.
- **Overview** muestra la tensión, la corriente y la potencia en tres líneas con letra de 27 px y tres decimales (mV, mA y mW), sin recuadros, y abajo una línea con el protocolo, las flechas de sentido y el punto de actividad. La versión completa muestra REC en la cabecera mientras graba. Para que quepa, Overview no muestra ayuda inferior ni el cuadro MAX. Los máximos se siguen registrando y guardando en las capturas, y mantener OK los reinicia. STATS muestra el máximo del intervalo de Graph.
- **ENERGY** sigue el mismo diseño: carga (Ah), energía (Wh) y tiempo en tres líneas grandes sin recuadros. Un total demasiado largo se desplaza a la derecha y, si aun así no cabe, usa letra de 19 px. Al mantener OK, el fondo de las líneas se llena de izquierda a derecha hasta reiniciar. La ayuda inferior indica cómo se guardan los totales, por ejemplo **hold OK reset  save 30s**.
- Graph dedica 96 filas de píxeles a la curva al navegar por pestañas y 83 al editar o elegir grupo. La escala, la magnitud y el intervalo siguen encima. Pulsa la flecha derecha desde Graph para ver STATS y la izquierda para volver. Si estás ajustando la gráfica, pulsa primero Back para salir del ajuste. STATS muestra NOW y MAX para el mismo intervalo, con una fila para tensión, otra para corriente y otra para potencia. La pestaña siguiente es Ripple.
- RIPPLE muestra la señal en una cuadrícula de 8 × 4 divisiones. Hay 96 píxeles de altura entre los extremos y 80 al editar o elegir grupo. Se ven RUN/HOLD, la escala vertical y la base de tiempo. OK abre los ajustes y pasa de tiempo a escala y luego a RUN/HOLD. Usa las flechas para cambiar el ajuste y Back para volver a la curva grande. Un OK mantenido dentro del ajuste restaura los valores iniciales.
- Pulsa la flecha derecha desde RIPPLE para ver FFT. Allí se muestran el pico a pico, RMS, las tres frecuencias principales cuando están disponibles, el espectro y la tensión y corriente del bus. Las barras indican intensidad relativa y miden 2 píxeles de ancho. Debajo hay una cuadrícula como la de Graph: cada fila equivale a un cuarto del pico más fuerte y cada columna a un paso redondo de frecuencia, marcado también bajo el eje. La ayuda inferior indica su valor, por ejemplo **100kHz/div**. La izquierda vuelve a RIPPLE. HOLD conserva la captura al cambiar entre las dos pestañas. La tensión y corriente del bus siguen en directo. Al salir de ambas pestañas o cambiar la base de tiempo se reanuda la captura. Las imágenes ripple_screen.webp, ripple_edit.webp y ripple_fft.webp usan la misma señal simulada.
- El visor local recrea los listados en grande. El tamaño elegido en el momento de una captura no se guarda. El visor web original puede mostrar ocho líneas. Las dos imágenes belkin_1 y belkin_2 son ejemplos generados a partir de perfiles de una BPB029, sin mediciones nuevas.

## Arranque en passthrough (OFF/PASS)

El chip PD arranca con sus resistencias de pull-down conectadas. En passthrough el medidor las desconecta nada más arrancar, antes de leer los ajustes de la memoria flash y de iniciar los sensores. Tras un encendido lo hace en el mismo instante del reinicio, antes incluso de preparar la RAM y los relojes: lee solo dos registros del chip y, después, la tarea PD comprueba todos los demás. Así no le da tiempo a un cargador estricto a cortar la alimentación. Para escuchar la negociación PD, el medidor elige la línea CC con sus propias lecturas de tensión (las de la página Lines), sin conmutar el chip entre CC1 y CC2. Mientras las del medidor y las del dispositivo están conectadas a la vez, un cargador estricto puede interpretar que no hay ningún dispositivo y cortar la alimentación, lo que reinicia el medidor. En System, la fila **CC RD OFF** indica cuántos milisegundos tardó en desconectarlas desde que arrancó el firmware.

## Historial de Graph

En Graph, pulsa OK para seleccionar la magnitud, pulsa OK de nuevo y elige con las flechas AUTO, 10s, 30s, 1, 2, 5, 10 o 30 minutos, 1h, 2h o 3h. Confirma con OK. Mantener OK en directo borra el historial del gráfico.

Graph desplaza la señal según el reloj, a pasos de un píxel cuando la pantalla puede seguir el ritmo. En 10s son 23 píxeles por segundo. Se conservan las subidas y bajadas de los puntos que comparten columna y se refuerzan las pendientes pronunciadas. El refresco de pantalla no aumenta la frecuencia de muestreo.

La cuadrícula de Graph tiene 10 divisiones de tiempo y 5 de amplitud, con el cero en la base. En la vista completa se indican el fondo de escala y el valor de cada división vertical. Por ejemplo, con **20V 4V/div** y **10s**, cada cuadro equivale a 4 V de alto y a 1 segundo de ancho. La tercera línea desde el cero indica 12 V. La imagen graph_volts.webp muestra este ejemplo. La magnitud aparece en la cabecera con su inicial y su color: **P** (potencia), **V** (tensión) o **C** (corriente). Mientras la eliges con las flechas se muestra el nombre completo.

El historial empieza automáticamente y sigue en otras pantallas. Cambiar de intervalo conserva los datos.

- **10s y 30s** guardan 50 y 150 puntos. Cada punto conserva por separado los máximos de tensión, corriente y potencia leídos en 200 ms, antes de calcular los promedios. NOW muestra la última lectura y MAX el máximo de cada magnitud en la ventana. El sensor puede atenuar o perder transitorios breves. Las imágenes graph_10s.webp y graph_30s.webp ilustran picos simulados.
- **De 1min a 10min** se muestra un promedio por segundo. NOW sigue mostrando el último segundo completado.
- **30min, 1h, 2h y 3h** conservan los mismos 600 promedios de los últimos diez minutos. Cada vista añade a la izquierda los datos anteriores en bloques de hasta 30 segundos. En total hay 640, 700, 820 y 940 puntos respectivamente. Los cursores A/B usan los tiempos de la curva congelada, también al cruzar el límite de los diez minutos.
- Cada segundo que sale de los diez minutos recientes pasa al bloque correspondiente. Cada bloque conserva los máximos independientes de tensión, corriente y potencia de los promedios de un segundo. Pueden corresponder a instantes distintos. Una bajada breve puede quedar oculta en un bloque. Los bloques sin lecturas se dejan vacíos. Como se incluye el bloque en curso, la cobertura puede ser hasta 29 segundos inferior al intervalo indicado.
- La pantalla agrupa varios puntos en cada una de sus 230 columnas. En 1h caben unos 16 segundos por píxel y en 3h unos 47. Los cambios rápidos pueden verse como líneas verticales. En 3h cada cuadro horizontal equivale a 18 minutos, y la vista completa lo indica en la cabecera como **18min/div**.
- El gráfico reside en RAM y se pierde al reiniciar. En la versión completa, para guardar una sesión aparte, mantén ambas flechas 0,5 s y comprueba REC. Charging Logs guarda muestras selectivas, con capacidad limitada. Detén la grabación y espera a que desaparezca REC antes de desenchufar. Guarda una copia de CHARGE LOG. La captura de Graph conserva los textos, no la curva completa.
- Las imágenes graph_2h.webp y stats_screen.webp muestran la misma sesión simulada con un pico al principio y un tramo sin lecturas. La imagen graph_3h.webp muestra una sesión simulada de tres horas.

## Antes de instalar

1. Comprueba que la compilación ha terminado correctamente y revisa las imágenes de la carpeta `pantallas`. Si vienes de la versión con registros, guarda antes las sesiones y capturas que quieras conservar. Con la grabación detenida y la salida desconectada, en OFF/PASS mantén ambas flechas mientras enchufas el medidor al PC y copia la unidad CHARGE LOG. Expulsa y desconecta.
2. Usa el flasher incluido junto con la imagen de **la misma compilación**. El instalador USB de dos etapas y su flasher comparten un identificador. No mezcles archivos de otras versiones. La compilación de Actions usa el identificador público del fork `Chrislna.github.io`.
3. Abre PowerShell en la carpeta del resultado extraído. Compara los SHA256 con el registro del trabajo de compilación o con una copia fiable de SHA256SUMS. Haz la simulación sin conectar el medidor.

```powershell
Get-FileHash .\firmware.X1C, .\flasher.exe -Algorithm SHA256
Get-Content .\SHA256SUMS
$hash = ((Get-Content .\SHA256SUMS | Where-Object { $_ -match '  firmware\.X1C$' }) -split ' ')[0]
.\flasher.exe --dry-run --image .\firmware.X1C --confirm-sha256 $hash
```

Si falla alguna comprobación, detente. Los controles de software no prueban que el equipo vaya a arrancar. Para instalar voluntariamente, deja la salida sin carga, conecta un único medidor al PC con cable de datos manteniendo **Back + OK** y sigue la [guía del proyecto](https://github.com/kralonur/kws-x1-standalone-rs/blob/7984e8af496e617aaad42e6d78a88662d89bd201/docs/flashing.md). Ejecuta en la misma sesión:

```powershell
.\flasher.exe --image .\firmware.X1C --confirm-sha256 $hash
```

Mantén el USB conectado hasta ver **Overview**, incluso si el programa indica que terminó la transferencia. Si el dispositivo no arranca, consulta la sección de recuperación de la guía y vuelve a una imagen conocida con su flasher. No conectes una carga mientras pruebes voltajes o perfiles.
