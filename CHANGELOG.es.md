# Historial de cambios

Numeración: `0.<hito>.<corrección>`. El número de **protocolo** de red es independiente: un cliente y un servidor solo se entienden si coincide.
Cuando cambia el protocolo, **actualiza el servidor antes que los clientes**. La guía completa está en `README`.

## 0.37.0 — cancelación de eco en altavoces (protocolo 10, sin cambios)

- **Cancelación de eco** (Ajustes, desactivada por defecto): si escuchas por altavoces, tu micrófono ya no devuelve a los demás las voces y los sonidos que reproduce Riftcom.
- No actúa sobre el sonido de los juegos ni de otros programas. Con auriculares, déjala desactivada.
- El servidor no cambia.

## 0.36.3 — fin de la recuperación de un servidor Docker (protocolo 10, sin cambios)

- **Servidor Docker**: al final de `riftcom-docker adopt`, el script te deja comprobarlo y luego propone eliminar el contenedor antiguo si todo funciona, o volver a ponerlo en marcha. Los datos nunca se borran.
- Nada cambia en las aplicaciones de Windows.

## 0.36.2 — Docker Compose instalado por el script (protocolo 10, sin cambios)

- **Servidor Docker**: cuando falta Docker Compose, responder «y» ahora lo instala de verdad. La respuesta se ignoraba.
- Nada cambia en las aplicaciones de Windows.

## 0.36.1 — script para Docker (protocolo 10, sin cambios)

- **Servidor Docker**: un solo script, `install-docker.sh`, instala, actualiza, detiene, inicia y configura los servidores. Después se llama `riftcom-docker`.
- **Docker Compose** es ahora necesario. Si falta, el script propone instalarlo en Debian, Ubuntu y Mint.
- **Servidor ya iniciado a mano**: `riftcom-docker adopt <contenedor>` lo retoma con sus datos.
- Nada cambia en las aplicaciones de Windows.

## 0.36.0 — encuadre de imágenes y rol mostrado (protocolo 10, sin cambios)

- **Encuadre**: un avatar o el icono de un servidor se encuadra antes de enviarlo, como el banner.
- **Imagen completa**: un avatar, un icono o un banner se puede reducir hasta verlo entero. El vacío se rellena con la propia imagen, desenfocada.
- **Avatar en los Ajustes**: se elige sin estar conectado.
- **Rol mostrado**: cuando varios roles tienen la misma prioridad, se muestra el que da más permisos y, después, el primero por orden alfabético. Ya no depende del orden en que se asignaron. **El servidor debe estar actualizado.**

## 0.35.0 — sonidos largos en el soundboard (protocolo 10, sin cambios)

- **Nuevo permiso** `long_sounds` (*Sonidos largos*): los roles que lo tienen envían sonidos de hasta 5 minutos, por ejemplo un himno antes de una carrera. Sin él, el límite sigue siendo de 30 segundos. Los roles con todos los permisos ya lo tienen.
- **Actualiza primero el servidor** y después los clientes que envían estos sonidos. Quienes escuchan no tienen que hacer nada.

## 0.34.3 — versiones nuevas anunciadas antes (protocolo 10, sin cambios)

- **Versión nueva**: el cliente y la aplicación de servidor la buscan cada vez que se abren (como máximo una vez por hora) y después una vez al día mientras sigan abiertos. Antes, el aviso podía tardar hasta el día siguiente.

## 0.34.2 — respuesta visible a «Comprobar ahora» (protocolo 10, sin cambios)

- **Comprobar ahora** (cliente y aplicación de servidor): una versión nueva se anuncia en una ventana de la aplicación. Antes, el aviso aparecía arriba, fuera de la vista. La comprobación automática conserva su aviso discreto.

## 0.34.1 — pestañas más claras, doble clic (protocolo 10, sin cambios)

- Pestañas: el micrófono y los auriculares cortados se ven en cada pestaña, aunque no sea la mostrada.
- Doble clic en una persona: abre sus mensajes privados.
- Interfaz en inglés, español, italiano y alemán: los permisos de los roles, los atajos combinados y los detalles de los canales ya están traducidos.

## 0.34.0 — servidor Linux (protocolo 10, sin cambios)

- **Servidor Linux** para VPS, Raspberry Pi o PC (x86_64 y ARM de 64 bits), que se instala con un solo script. Funciona como servicio, se reinicia con la máquina y puede alojar varios servidores.
- **Imagen Docker**, con un ejemplo listo para usar con dos servidores.
- **`riftcom-server`**: una sola carpeta de datos (`--data`), ajustes mediante variables de entorno, contraseña en un archivo y parada limpia.
- Los archivos son los mismos que en Windows: un servidor puede pasar de uno a otro conservando su huella.
- No cambia nada en las aplicaciones de Windows. La API REST para Linux llegará más adelante.

## 0.33.1 — pestañas y servidores ordenables (protocolo 10, sin cambios)

- **Pestañas**: arrastra una pestaña para moverla. La tecla «pestaña siguiente» sigue este nuevo orden.
- **Server Hub**: arrastra una fila para cambiar el orden de tus servidores. Se recuerda entre un inicio y otro.
- No cambia nada en el servidor.

## 0.33.0 — personalización y varios servidores (protocolo 10, sin cambios)

- **Personalización**: pon a tu servidor un nombre, un icono y un banner, en la nueva pestaña *Servidor* del Admin Node. Todos los ven al instante, en lugar de la dirección.
- **El cliente recuerda** el icono y el nombre de cada servidor: el Server Hub los muestra incluso sin conexión. Cuando un servidor cambia de icono, el nuevo sustituye al antiguo.
- **Número de plazas** ajustable de 2 a 512, con plazas reservadas si quieres.
- **Nuevos permisos** `edit_server` (personalizar) y `reserved_slot` (usar las plazas reservadas). Los roles con todos los permisos ya los tienen.
- **Varios servidores** en la misma aplicación, cada uno con su puerto, su contraseña, sus canales, sus roles y sus vetados. Tu servidor actual no cambia: pasa a ser el primero de la lista.
- **Servidor lleno**: una clave de privilegio ya no se pierde si todas las plazas están ocupadas.
- Actualiza el **servidor** y después los clientes. Las versiones anteriores siguen conectándose, sin ver la personalización.

## 0.32.0 — pestañas, varios servidores a la vez (protocolo 10, sin cambios)

- **Pestañas**: abre otras conexiones con el botón **+**, hasta ocho, hacia otros servidores o hacia el mismo. Cada pestaña tiene su canal y su chat.
- **Micrófono automático**: solo habla en la pestaña activa y calla en las otras, que sigues oyendo a un volumen ajustable. Un clic o una tecla, incluso en el juego, pasa de una a otra.
- **Indicadores** en las otras pestañas: alguien habla, te susurra o te ha escrito.
- **Nuevo permiso** `double_connection`: conectarse dos veces al mismo servidor, en dos canales. Un pequeño **2** marca la segunda conexión. Los roles con todos los permisos ya lo tienen.
- Tras un corte, cada pestaña recupera su sitio sin dejar un «fantasma».
- Actualiza primero el **servidor** para la conexión doble. Los servidores distintos funcionan sin esperar.

## 0.31.0 — soundboard (protocolo 10, sin cambios)

- **Soundboard**: una cuadrícula de sonidos que se lanzan con un clic o una tecla, incluso en el juego. Eliges el número de filas y columnas y, para cada casilla, el nombre, el color, el archivo (30 segundos como máximo), el volumen y el destino: tu canal o un perfil Whisper.
- **Nuevo permiso** `soundboard`: el menú solo aparece para los roles que lo tienen. Los roles con todos los permisos ya lo tienen.
- **Micrófono cortado durante el sonido**, ajustable en cada casilla. *Escuchar solo yo* permite probar sin molestar, y *Stop* lo detiene todo.
- **Compartir**: exporta tu cuadrícula con sus sonidos o importa la de otra persona. Las teclas no se comparten.
- Actualiza primero el **servidor**: sin él, el permiso no existe y el menú permanece oculto. Los clientes más antiguos oyen los sonidos sin actualizarse.

## 0.30.0 — mensaje de bienvenida y sonidos (protocolo 10, sin cambios)

- **Mensaje de bienvenida**: escribe en el Admin Node un texto que se muestra en cada conexión, en el chat o en una ventana. `{pseudo}` se convierte en el apodo de la persona.
- **Nuevo permiso** `edit_welcome` para elegir qué roles pueden modificarlo. Los roles con todos los permisos ya lo tienen.
- **Sonidos** cuando entras en un canal, cuando alguien llega o sale, al desconectarte y, si quieres, para los mensajes privados. Cuatro estilos, volumen aparte y tus propios archivos si lo prefieres.
- **Sin ráfagas**: cincuenta personas movidas de golpe solo producen un sonido. Con el sonido cortado, no suena nada.
- Actualiza el **servidor** y luego los clientes para tener el mensaje de bienvenida. Los clientes más antiguos siguen conectándose, sin verlo.
- **Icono en blanco corregido**: tras desinstalar y volver a instalar, la barra de tareas muestra de nuevo el icono de Riftcom. En ese caso hay que volver a anclarlo; una actualización en un clic conserva el anclaje.
- **Instalador**: sobre una versión anterior, ahora propone instalar directamente la nueva, sin desinstalar. Se conservan los ajustes y el anclaje.

## 0.29.1 — volumen por persona (protocolo 10, sin cambios)

- **Volumen por persona más eficaz**: al 200 %, se oye a la persona aproximadamente el doble de fuerte (+10 dB en lugar de +6).
- **Sin saturación**: un limitador contiene los picos en lugar de cortarlos, incluso cuando varias personas hablan fuerte a la vez.
- **Volumen recordado** para cada persona y cada servidor, incluso tras una reconexión, un reinicio o un cambio de apodo. Una persona ajustada al 0 % se indica en la lista.
- Anuncios forzados: se oyen como mínimo al 100 % y conservan un volumen que hayas aumentado.

## 0.29.0 — susurros visibles y ventanas pequeñas (protocolo 10, sin cambios)

- **Se ve quién te susurra**: su avatar aparece rodeado del color de su rol, con un altavoz junto a su nombre, o un megáfono para un anuncio forzado. Solo lo ven los destinatarios del susurro.
- **Añadir un canal con clic derecho** desde la ventana principal: en la lista de canales (*Nuevo canal…*) o en un canal (*Añadir un subcanal…*), para quien pueda gestionar los canales.
- **Admin Node** ya solo aparece para las personas que tienen permisos de administración.
- **Ventanas pequeñas**: el chat conserva siempre un ancho utilizable, las columnas se estrechan solas y después recuperan el ancho elegido; se acabaron los textos superpuestos y el botón *Enviar* que desaparecía.

## 0.28.1 — mantenimiento (protocolo 10, sin cambios)

- **Aplicación de servidor**: los botones de la parte inferior del panel de control están alineados y agrupados; *Salir* queda aparte.
- Claves de API: el campo del nombre de la clave, aplastado y casi invisible, ha recuperado su espacio.

## 0.28.0 — actualización del servidor con un clic (protocolo 10, sin cambios)

- **Aplicación de servidor: la actualización se instala desde el panel de control.** El aviso ofrece *Actualizar*: la descarga se hace mientras el servidor funciona y después la aplicación se instala y se reinicia junto con el servidor.
- **No se desconecta a nadie sin tu confirmación**: el aviso indica cuántas personas están conectadas y espera a que pulses *Instalar y reiniciar*. Si no hay nadie, la instalación es inmediata. Después los clientes se vuelven a conectar solos.
- La misma protección que el cliente: se rechaza un instalador cuya firma o versión no coincida.
- Para la aplicación de servidor, esta versión todavía se instala a mano; las siguientes se harán con un clic.

## 0.27.1 — mantenimiento (protocolo 10, sin cambios)

- Primera versión que la actualización con un clic ofrece a los clientes 0.27.0. Nada cambia en el uso.
- Las pruebas del servidor quedan aisladas de una posible instalación antigua de OpenVox en el mismo PC.

## 0.27.0 — actualización con un clic (protocolo 10, sin cambios)

- **Cliente de Windows: la actualización se instala desde la aplicación.** El aviso ofrece *Actualizar*: la descarga se hace en segundo plano y después la aplicación se cierra, se instala y se reinicia. Si estás conectado a un servidor, espera a que pulses *Instalar y reiniciar*.
- **Actualizaciones firmadas**: se rechaza un instalador cuya firma o versión no coincida. Si algo falla, el botón abre la página de descarga, como antes.
- Esta versión todavía se instala a mano; las siguientes se harán con un clic. La aplicación de servidor sigue limitándose a avisar.

## 0.26.0 — español, italiano y alemán (protocolo 10, sin cambios)

- **Tres idiomas nuevos** para el cliente y la aplicación de servidor: español, italiano y alemán (Ajustes → Idioma). Son traducciones automáticas: se agradece que las revise un hablante nativo.
- El README y este historial están disponibles en esos idiomas; los instaladores ofrecen la página en el idioma de Windows (el propio asistente del instalador también está en esos idiomas). El menú del icono se traduce igualmente.
- Al confirmar un cambio de huella digital se acepta la palabra mostrada en el idioma actual (REEMPLAZAR, SOSTITUISCI, ERSETZEN…), además de REMPLACER y REPLACE.

## 0.25.6 — aviso de versión (protocolo 10, sin cambios)

- La comprobación «una vez al día» ya no se marca como hecha cuando GitHub no respondió o aún no se había publicado ninguna versión: un fallo ya no bloquea el aviso durante 23 horas. El cliente también vuelve a comprobar cada hora.

## 0.25.5 — aplicación de servidor (protocolo 10, sin cambios)

- **La aplicación de servidor avisa de las nuevas versiones**: aviso en el panel de control (Descargar / Omitir esta versión / Más tarde), comprobado como máximo una vez al día (el servidor vuelve a comprobar cada hora porque permanece abierto mucho tiempo), casilla y botón «Comprobar ahora».

## 0.25.4 — presentación en GitHub (protocolo 10, sin cambios)

- README: logotipo, insignias, capturas de pantalla (en francés y en inglés) y una lista de características en la parte superior de la página de GitHub; este bloque no se incluye en las páginas instaladas con la aplicación.

## 0.25.3 — documentación (protocolo 10, sin cambios)

- `deploy/windows`: guía y script de instalación hechos genéricos (sin más referencias a un alojamiento o servidor concreto).

## 0.25.2 — scripts de despliegue (protocolo 10, sin cambios)

- **`deploy/windows`**: el script de instalación seguía buscando el antiguo prefijo de clave (`OVX-`) y por eso nunca mostraba la clave de privilegio de administrador del primer inicio (`RFC-…`); corregido. El registro se aparta a partir de 5 MB. La guía se ha actualizado (sección del antiguo protocolo eliminada, enlaces a la aplicación de servidor y a la página de versiones).

## 0.25.1 — repositorio de GitHub (protocolo 10, sin cambios)

- El aviso de nueva versión consulta ahora el repositorio `caterkiller2006/riftcom`. `.gitignore` también excluye los accesos directos `.lnk`.

## 0.25.0 — publicación (protocolo 10, sin cambios)

- **Proyecto listo para GitHub**: licencia MPL-2.0 (`LICENSE`), `SECURITY.md`, `CONTRIBUTING.md`, plantillas de incidencias, `.gitignore` (que deja fuera las claves y los ajustes locales).
- **GitHub Actions**: pruebas en cada cambio (`ci.yml`); con cada etiqueta `vX.Y.Z` se construyen y publican los instaladores de Windows del cliente y de la aplicación de servidor (`release.yml`).
- **Cliente: aviso de nueva versión** — aviso dentro de la aplicación (Descargar / Omitir esta versión / Más tarde), comprobado como máximo una vez al día, ajustable y comprobable a demanda en Ajustes. La actualización automática con un clic llegará más adelante.

## 0.24.3 — instalador (protocolo 10, sin cambios)

- **El anclaje en la barra de tareas sobrevive a las actualizaciones** (cliente y aplicación de servidor): el instalador aparta el acceso directo anclado antes de desinstalar la versión antigua y después lo vuelve a poner. La protección se aplica a partir de la *siguiente* actualización (el desinstalador de la versión antigua tiene que conocerla).

## 0.24.2 — correcciones y mejoras (protocolo 10, sin cambios)

**Aplicación de servidor**
- **Una clave de API = su propia identidad**: su **nombre pasa a ser su apodo** en el servidor y eliges su **rol** al crearla (el rol «api» ya no es obligatorio). Se pueden distinguir varias API en los registros y en la lista de usuarios conectados.
  Un punto indica si la conexión de cada clave funciona. Para derechos particulares, crea antes un rol en el Admin Node.
- **Las llamadas a la API figuran en el registro del servidor**, con el nombre de la clave.
- **Registros en disco con rotación** (`logs\`, 5 MB por archivo, 6 archivos como máximo, es decir, 30 MB) y un botón **Abrir la carpeta de registros**.
- Las claves de API creadas antes siguen funcionando (rol «api»; se reconectan con su nombre como apodo).

**Cliente**
- **Conexión directa**: botón *Guardar este servidor en el Server Hub…*, que abre el Hub con el formulario relleno.
- **La barra de audio de abajo (micrófono, auriculares, umbral, volumen, desconexión) sigue visible en todas las páginas**: Whisper, Server Hub y Admin Node.
- **Lista de canales**: los usuarios se ordenan por el peso de su rol más alto (un administrador por encima de un piloto) y después alfabéticamente.
- **Server Hub**: puedes conectarte a otro servidor sin volver al cliente de voz; un aviso indica que te desconecta del actual.

## 0.24.1 — corrección (protocolo 10, sin cambios)

- **Menú contraído: logotipo e iconos corregidos** (el logotipo ya no se deforma, los iconos están centrados en su resaltado; se conserva la insignia de mensajes privados).
- **Inglés: confirmar una huella digital cambiada** solo aceptaba «REMPLACER» aunque la pantalla pedía «REPLACE»: ahora se aceptan ambas.
- **Documentación**: README e historial reescritos, en francés y en inglés. Los instaladores los copian junto al programa (páginas HTML) y ofrecen abrirlos al final de la instalación.

## 0.24.0 — hito 24 (protocolo 10, sin cambios)

**Disposición ajustable**
- El menú izquierdo puede **contraerse a iconos**; el panel derecho (inspector) puede **ocultarse**.
- **Los separadores se pueden arrastrar con el ratón** (menú, lista de canales, inspector); doble clic = tamaño original; flechas del teclado; las opciones se recuerdan.

## 0.23.1 — corrección (protocolo 10, sin cambios)

- **Corregido: habían desaparecido los colores de los roles, las sangrías y los puntos** en el Admin Node y en otros sitios (un efecto secundario técnico de los temas).
- **Se pueden modificar el nombre y el color del rol de administrador**: un rol con todos los permisos puede renombrar y cambiar el color de cualquier rol, incluido el suyo («Almirante», «Jefazo»…).
  Su prioridad y sus derechos quedan congelados; el servidor rechaza cualquier otra cosa.
- Actualiza el servidor para aprovechar el cambio de nombre de los roles.

## 0.23.0 — hito 23 (protocolo 10, sin cambios)

**Temas**
- Cuatro temas integrados (**Riftcom sombre**, **Cendre**, **Indigo**, **Clair**), que se eligen en Ajustes con vista previa instantánea.
- **Temas personalizados**: una carpeta con un archivo `theme.css`, sin herramientas y sin recompilar; botón «Carpeta de temas» en Ajustes. Guía en el README.
- **Colores de rol siempre legibles**: el texto de un rol casi negro (o casi blanco, o pastel) se aclara o se oscurece según el tema; el punto conserva el color real.

## 0.22.0 — hito 22 (protocolo 10, sin cambios)

- **Seleccionar a varias personas**: Ctrl + clic (añadir / quitar) y Mayús + clic (intervalo).
- **Susurros**: añadir una selección o un canal (sus ocupantes) a un perfil, o crear un perfil con esas personas (16 destinatarios como máximo).
- **Roles en bloque**: dar o quitar un rol a una selección, a los ocupantes de un canal o a una sola persona, con un resumen.

## 0.21.0 — hito 21 (protocolo 10, sin cambios)

- **API REST integrada en la aplicación de servidor**: tarjeta «API REST (HTTPS)» en el panel de control (activar, puerto, acceso a la red, claves de API creadas y revocadas con un clic,
  huella digital del certificado). Se reinicia con el servidor y se da a sí misma el rol `api`. `riftcom-api` sigue disponible como programa independiente.

## 0.20.0 — hito 20 (protocolo 10, sin cambios)

- **Mensajes privados**: se muestra el avatar de la otra persona.
- **Teclas**: los nombres siguen la distribución real del teclado (AZERTY incluido: «&», «é», «!»…); se pueden usar más teclas (Pausa, Bloq Num, teclas multimedia…).
- **Contraseña recordada**: ya no hay fallos silenciosos (se vuelve a leer el almacén de Windows tras guardar, y se explican los problemas).
- **Reducción de ruido** (opción en Ajustes, cálculo local, desactivada por defecto).

## 0.19.0 — hito 19 (protocolo 10, sin cambios)

- **API REST sobre HTTPS: `riftcom-api`**: canales, usuarios, roles, claves de privilegio, exportación / importación; claves de API revocables; el servidor vuelve a comprobar cada acción.
- **Compartir perfiles de susurro**: exportar e importar (sin las teclas).

## 0.18.0 — hito 18 (protocolo 10)

- **El proyecto pasa a llamarse Riftcom**: nuevo nombre, nuevos iconos. Los datos de la instalación anterior se **copian** en el primer inicio (identidad, servidores conocidos, ajustes;
  en el servidor: clave, canales, roles, identidades). Los instaladores desinstalan OpenVox sin tocar los datos.
- **Atajos combinados** (hasta 4 teclas) para el push-to-talk y los susurros; nuevos atajos **Silenciar el micrófono** y **Ensordecer**.
- **Un administrador puede darse roles** de menor prioridad que la suya.
- **Claves de privilegio desde la aplicación** (Admin Node › Claves e importación/exportación).
- **Exportación / importación de canales en JSON**, combinar o reemplazar, todo o nada.
- **`riftcom-ctl`**: herramienta de línea de comandos para automatizar un servidor; rol `api` por defecto.
- Protocolo 10: recompila el servidor y los clientes a la vez.

## 0.17.0 — hito 17 (protocolo 9)

- **Roles releídos desde `riftcom_identities.json`**: un cambio manual se aplica de inmediato, sin reiniciar, también a las personas conectadas.
- **Un administrador puede añadir un rol a otro administrador** (nunca quitárselo).
- **Silenciado**: micrófono tachado en rojo. **«X te ha silenciado»**: se te avisa cuando alguien te silencia en su equipo.
- **Nivel del micrófono** ajustable (0 a 300 %), con vista previa en directo.
- Protocolo 9.

## 0.16.1 — correcciones (protocolo 8, sin cambios)

- Servidor de Windows: corregido el falso aviso «el firewall no deja pasar el puerto».
- Servidor de Windows: el selector de idioma ya no vuelve al idioma anterior.

## 0.16.0 — hito 16 (protocolo 8, sin cambios)

- **Server Hub**: contraseña opcional por servidor (guardada en el almacén de credenciales de Windows, nunca en los ajustes); **servidor favorito** y conexión automática al iniciar.
- Servidor de Windows: la lista de roles se actualiza en directo; menos alertas del antivirus (ya no hay PowerShell ni comandos codificados).

## 0.15.0 — hito 15 (protocolo 8, sin cambios)

- **Traducción al francés / inglés** del cliente y de la aplicación de servidor (automática, francés o inglés), ampliable con un archivo de diccionario. Los apodos, los nombres de canales y de roles y los mensajes no se traducen nunca.
- Icono propio del servidor. Instaladores en francés y en inglés.

## 0.14.0 — hito 14 (protocolo 8, sin cambios)

- **Riftcom Server para Windows**: sin consola, icono en el área de notificaciones, asistente de primer inicio, panel de control, regla de firewall automática, instalador.
  Se recuperan los datos de una instalación con scripts (`C:\Riftcom\data`).
- Cliente: «Minimizar al área de notificaciones».

## 0.13.0 — hito 13 (protocolo 8)

- **Área de notificaciones**: el cliente puede minimizarse sin desconectarse (la voz, el push-to-talk y los susurros siguen funcionando).
- **Server Hub**: lista de tus servidores.
- **Vetos**: lista y «Levantar el veto» en el Admin Node.

## 0.12.0 — hito 12 (protocolo 7)

- **Mover un rol entero** a un canal.
- **Cambiar tu propio apodo** (el apodo de la pantalla de conexión conserva la prioridad, salvo que se imponga uno).
- **Avatares** (imágenes recortadas y reducidas, guardadas solo en la memoria del servidor).

## 0.11.0 — hito 11 (protocolo 6)

- **Traslados forzosos** (una o varias personas, incluso a un canal cerrado o lleno) y **silencio impuesto** (una persona, un canal, un rol); selección múltiple y arrastrar y soltar.
- Nuevos permisos `move_users` y `mute_users` que se conceden en el Admin Node en un servidor existente.

## 0.10.0 — hito 10 (protocolo 5)

- **Admin Node**: gestión de canales y editor gráfico de roles y permisos, con salvaguardas en el servidor.
- Contraseñas de canal guardadas con hash.

## 0.9.0 — hito 9 (protocolo 4)

- Destinatarios de susurro recordados por **identificador** (renombrar ya no rompe nada).
- **Mensajes privados** en pestañas, sin que el servidor conserve nada.
- Números de versión mostrados (cliente y servidor).

## Antes

Hitos 1 a 8: protocolo y relé UDP cifrado, cliente de consola, contraseña, canales y chat, aplicación de escritorio, push-to-talk, reconexión automática, identidades, roles y permisos,
susurros y anuncios forzados, aviso de versión incompatible, despliegue en Windows.
