<!-- gh:start -->
<p align="center"><img src="docs/images/logo.png" width="112" alt="Logo de Riftcom"></p>
<h1 align="center">Riftcom</h1>
<p align="center"><strong>Chat de voz gratuito, ligero y autoalojado.</strong><br>Una alternativa a TeamSpeak 3, escrita en Rust.</p>
<p align="center">
  <a href="https://github.com/caterkiller2006/riftcom/releases/latest"><img src="https://img.shields.io/github/v/release/caterkiller2006/riftcom?label=versi%C3%B3n&color=2f7fd6" alt="Última versión"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licencia-MPL--2.0-2f7fd6" alt="Licencia MPL-2.0"></a>
  <a href="https://github.com/caterkiller2006/riftcom/actions/workflows/ci.yml"><img src="https://github.com/caterkiller2006/riftcom/actions/workflows/ci.yml/badge.svg" alt="Pruebas"></a>
  <img src="https://img.shields.io/badge/Windows-cliente%20%2B%20servidor-2f7fd6" alt="Windows">
  <img src="https://img.shields.io/badge/Linux-servidor-2f7fd6" alt="Linux">
  <img src="https://img.shields.io/badge/Android-client-2f7fd6" alt="Android">
</p>
<p align="center"><a href="README.md">Français</a> · <a href="README.en.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.it.md">Italiano</a> · <a href="README.de.md">Deutsch</a> · <a href="CHANGELOG.es.md">Historial de cambios</a></p>

<p align="center"><img src="docs/images/en-client.png" alt="El cliente de voz: canales, usuarios ordenados por rol, inspector" width="880"></p>

**¿Por qué Riftcom?** Un servidor propio, sin suscripción ni cuenta de terceros, en un único ejecutable.

- 🔒 **Comunicaciones cifradas** entre cada cliente y el servidor (ChaCha20-Poly1305), con la identidad del servidor comprobada mediante su huella digital.
- 🎙️ **Voz Opus** con detección de voz o push-to-talk, reducción de ruido, cancelación de eco y ganancia del micrófono.
- 🗣️ **Susurros** con atajo de teclado (a personas, canales o roles) y **anuncios forzados**.
- 🛡️ **Roles y permisos** editables en caliente, administración desde el cliente (*Admin Node*), vetos, canales protegidos.
- 🗂️ **Varios servidores a la vez**, cada uno en su pestaña, y el micrófono sigue a la pestaña mostrada.
- 🎵 **Soundboard**: tus sonidos con un clic o una tecla, hacia tu canal o un perfil de susurro.
- 🖼️ **Servidor personalizable**: nombre, icono, banner y mensaje de bienvenida.
- 🐧 **Servidor Windows o Linux**, con un script de instalación o Docker (PC y ARM de 64 bits).
- 📱 **Aplicación para Android**: voz con la pantalla apagada, chat, mensajes privados, soundboard y botón *Mantener* en la pantalla de bloqueo.
- 🔌 **API REST** (HTTPS) y línea de comandos para automatizar.
- 🎨 **Temas** (Riftcom oscuro, Cendre, Indigo, Clair…), interfaz en **francés, inglés, español, italiano y alemán**.

| | |
|---|---|
| <img src="docs/images/en-whisper.png" alt="Perfiles de susurro"><br><sub>Susurros con atajo de teclado</sub> | <img src="docs/images/en-hub.png" alt="Server Hub"><br><sub>Server Hub: tus servidores, a un clic</sub> |
| <img src="docs/images/en-soundboard.png" alt="Soundboard"><br><sub>Soundboard: tus sonidos, con un clic o una tecla</sub> | <img src="docs/images/en-server.png" alt="Admin Node"><br><sub>Tu servidor, a tu gusto: nombre, icono, banner</sub> |
| <img src="docs/images/en-admin.png" alt="Admin Node"><br><sub>Admin Node: roles y permisos</sub> | <img src="docs/images/en-theme-clair.png" alt="Tema claro"><br><sub>Temas: aquí «Clair» (claro)</sub> |

**Descarga**: los instaladores de Windows (cliente y aplicación de servidor) están en la página de [Releases](https://github.com/caterkiller2006/riftcom/releases/latest).
Windows mostrará una advertencia de SmartScreen (los instaladores aún no están firmados): «Más información» y después «Ejecutar de todas formas».

El servidor Linux se instala con un script o Docker: consulta [Instalar un servidor en Linux](#instalar-un-servidor-en-linux).

**Android**: [descarga la aplicación](https://github.com/caterkiller2006/riftcom/releases/download/android/riftcom-android.apk) (Android 8 o posterior) y sigue [estos pasos](#instalar-el-cliente-en-android).
<!-- gh:end -->

# Riftcom

Riftcom es una alternativa **gratuita, ligera y autoalojable** a TeamSpeak 3: canales de voz, chat, mensajes privados, susurros, anuncios,
roles y permisos, todo cifrado. Está escrito en Rust y se distribuye bajo la licencia MPL-2.0.

Este documento está dirigido a quienes **usan** Riftcom y a quienes lo **alojan**. Los cambios de cada versión figuran en `CHANGELOG`.

*Nota: la propia aplicación está disponible en francés, inglés, español, italiano y alemán. Las traducciones al español, al italiano y al alemán son automáticas: se agradece que las revise un hablante nativo. El contenido de los usuarios (apodos, nombres de canales y de roles, mensajes del chat) no se traduce nunca.*

## Contenido

1. [Qué incluye](#qué-incluye)
2. [Inicio rápido](#inicio-rápido)
3. [Usar el cliente](#usar-el-cliente)
4. [Alojar un servidor](#alojar-un-servidor)
5. [Automatización: `riftcom-ctl` y API REST](#automatización-riftcom-ctl-y-api-rest)
6. [Personalización: temas y disposición](#personalización-temas-y-disposición)
7. [Archivos que conviene guardar](#archivos-que-conviene-guardar)
8. [Seguridad](#seguridad)
9. [Versiones y actualizaciones](#versiones-y-actualizaciones)
10. [Solución de problemas](#solución-de-problemas)
11. [Compilar desde el código fuente](#compilar-desde-el-código-fuente)

## Qué incluye

| Programa | Función |
|---|---|
| **Riftcom** (cliente) | La aplicación de escritorio: conectarse, hablar, chatear, administrar. |
| **Riftcom para Android** | El cliente en el teléfono: canales, voz, chat y mensajes privados, incluso con la pantalla apagada. |
| **Riftcom Server** | El servidor de Windows como aplicación: icono en el área de notificaciones, asistente de primer inicio, panel de control, regla de firewall automática, API REST integrada. |
| **Servidor Linux** | El mismo servidor para un VPS, una Raspberry Pi o un PC con Linux: servicio systemd o imagen Docker (x86_64 y ARM de 64 bits). |
| `riftcom-server` | El mismo servidor en línea de comandos (Windows, Linux), para scripts y máquinas sin pantalla. |
| `riftcom-ctl` | Herramienta de línea de comandos para automatizar un servidor (exportar e importar canales, claves de privilegio). |
| `riftcom-api` | Servicio REST (HTTPS) independiente, para un servidor sin la aplicación o en otra máquina. |
| `riftcom-client` | Cliente de línea de comandos sin audio avanzado: útil para hacer pruebas. |

## Inicio rápido

### Instalar y poner en marcha un servidor (Windows)

1. Instala **Riftcom Server** (no hacen falta derechos de administrador) y ejecútalo.
2. El **asistente** pide una contraseña (o «servidor abierto»), el puerto UDP (9987 por defecto) y si el servidor debe iniciarse con Windows.
3. **Windows pide permiso para abrir el puerto en el firewall: acepta.** ¿Lo has rechazado? El servidor funciona, pero nadie puede llegar a él desde fuera:
   usa el botón «Reparar la regla del firewall» del panel de control.
4. Si el servidor está detrás de un router, **redirige el puerto UDP elegido** hacia el ordenador del servidor.
5. El asistente muestra la **huella digital** del servidor (dásela a tus usuarios) y una **clave de privilegio de administrador** de un solo uso: anótala, la introducirás en el cliente.

En el día a día: icono junto al reloj, clic izquierdo = ventana, clic derecho = Abrir / Cambiar el puerto… / Salir. El botón de cerrar de la ventana **no detiene** el servidor
(«Salir» sí: los usuarios se desconectan). El puerto o la contraseña se cambian en el panel de control (Ajustes, Aplicar): el servidor
se reinicia, los clientes se reconectan solos y, si el nuevo puerto no puede arrancar, se conserva el ajuste anterior.

### Instalar un servidor en Linux

Después, todo se ajusta desde el cliente (Admin Node), salvo el puerto y la contraseña. La API REST todavía no se incluye en la versión Linux.

**Con systemd** (Debian, Ubuntu, Fedora…):

    curl -fsSLO https://github.com/caterkiller2006/riftcom/releases/latest/download/install.sh
    sudo bash install.sh

El script pide un nombre, un puerto y una contraseña, y muestra la **huella** del servidor y la **clave de administrador** de un solo uso. El servidor funciona con una cuenta propia, sin derechos de administrador, y se reinicia con la máquina. Abre el **puerto UDP** en el cortafuegos (y en el proveedor de alojamiento si tiene uno).

    sudo riftcom-admin add            (un servidor más, con su puerto y sus datos)
    sudo riftcom-admin list
    sudo riftcom-admin key principal  (nueva clave de administrador para el servidor «principal»)
    sudo riftcom-admin log principal
    sudo riftcom-admin update         (última versión; vuelve la anterior si un servidor no arranca)

Cambiar el puerto: `/etc/riftcom/<nombre>.env`; la contraseña: `/etc/riftcom/<nombre>.password`; después, `sudo systemctl restart riftcom-server@<nombre>`.

**Con Docker**: hacen falta Docker **y su módulo Compose** (`docker compose version` debe responder). Si falta, el script propone instalarlo en Debian, Ubuntu y Mint; en otros sistemas, consulta [la página de Docker](https://docs.docker.com/compose/install/linux/).

    curl -fsSLO https://github.com/caterkiller2006/riftcom/releases/latest/download/install-docker.sh
    sudo bash install-docker.sh

El script pide un nombre, un puerto y una contraseña, y después muestra la **huella digital** y la **clave de administrador** de un solo uso. A continuación:

    sudo riftcom-docker update               (última versión; vuelve la anterior si un servidor no arranca)
    sudo riftcom-docker list                 (lista de servidores)
    sudo riftcom-docker stop principal       (detener)
    sudo riftcom-docker start principal      (iniciar)
    sudo riftcom-docker restart all          (reiniciar todos los servidores)
    sudo riftcom-docker log principal        (seguir el registro)
    sudo riftcom-docker key principal        (nueva clave de administrador)
    sudo riftcom-docker password principal   (cambiar la contraseña)
    sudo riftcom-docker port principal 9990  (cambiar el puerto UDP)
    sudo riftcom-docker add                  (un servidor más)

Los ajustes están en `/opt/riftcom/<nombre>` y los datos en un volumen de Docker que ni una actualización ni una retirada borran.

**Servidor ya iniciado a mano** con `docker run`: `sudo riftcom-docker adopt <contenedor>` lo retoma con sus datos, su puerto y su contraseña. Compruébalo después desde la aplicación: el script propone eliminar el contenedor antiguo si todo funciona, o volver a ponerlo en marcha.

**Sin el script**: parte de [`compose.yaml`](https://github.com/caterkiller2006/riftcom/blob/main/deploy/docker/compose.yaml) y de su [`.env.example`](https://github.com/caterkiller2006/riftcom/blob/main/deploy/docker/.env.example). Para actualizar, en su carpeta:

    docker compose pull
    docker compose up -d

Atención: Docker abre sus puertos por sí mismo, sin pasar por las reglas de `ufw`.

**Ajustes** mediante variables: `RIFTCOM_PORT`, `RIFTCOM_PASSWORD` o `RIFTCOM_PASSWORD_FILE` (archivo que contiene la contraseña), `RIFTCOM_NO_PASSWORD=1` (servidor abierto), `RIFTCOM_LOG_CHAT=1`, `RIFTCOM_DATA` (carpeta de datos).

**Venir de Windows**: instala el servidor Linux, detén los dos y copia los archivos `riftcom_*` de la carpeta de datos de Windows en la de Linux, reemplazando los suyos. El servidor conserva su huella, sus canales, sus roles y sus vetados. Con systemd, devuelve después los archivos a la cuenta del servidor: `sudo chown -R riftcom:riftcom /var/lib/riftcom/<nombre>`. No dejes los dos en marcha con la misma clave.

### Varios servidores en el mismo ordenador

En la aplicación del servidor, *Nuevo servidor* añade uno, con su nombre y su puerto UDP. Cada uno tiene su contraseña, sus plazas, sus canales, sus roles, sus vetados, su registro y su clave de privilegio: ser administrador o estar vetado en uno no cambia nada en el otro. Puedes partir de los canales y roles de un servidor existente; las personas y sus roles no se copian.

Cada servidor se ajusta, se detiene y se inicia por separado. Recuerda redirigir **cada puerto UDP** en tu router. *Quitar este servidor…* lo hace desaparecer de la aplicación, pero conserva su carpeta. La actualización afecta a todos los servidores a la vez.

### Conectarse con el cliente

1. Instala **Riftcom**, ejecútalo y permite el acceso al micrófono si Windows lo pide (Configuración > Privacidad > Micrófono > «Permitir que las aplicaciones de escritorio accedan al micrófono»).
2. Introduce la **dirección** del servidor (`mi-servidor.com` o `192.168.1.42:9987`), tu **apodo** y la **contraseña** del servidor.
3. **Primera conexión**: la aplicación muestra la **huella digital** del servidor. **Compárala con la que te dio el administrador** y confirma: queda memorizada.
   Si más adelante cambia, Riftcom te avisa y **no la acepta nunca automáticamente**.
4. Para ser administrador (o recibir un rol): introduce la **clave de privilegio** en su campo. Solo funciona una vez.

### Instalar el cliente en Android

Se necesita Android 8 o posterior y un procesador de 64 bits (casi todos los teléfonos desde 2017).

1. En el teléfono, descarga [`riftcom-android.apk`](https://github.com/caterkiller2006/riftcom/releases/download/android/riftcom-android.apk) y abre el archivo.
2. Android pide **permitir que tu navegador instale aplicaciones**: acepta y vuelve atrás. Play Protect también puede avisar de que no conoce la aplicación: no viene de Play Store.
3. Añade tu servidor con su dirección y **compara la huella digital** mostrada con la que da el administrador. Permite el micrófono y las notificaciones.

La voz continúa con la pantalla apagada. Con *Mantener para hablar*, la notificación de Riftcom abre un botón grande, incluso en la pantalla de bloqueo. La administración del servidor sigue en el PC.

**Sonidos**: si tu rol tiene el permiso `soundboard`, la pestaña *Sonidos* reproduce los archivos de audio de tu teléfono. Toca una casilla para enviarla y tócala otra vez para detenerla; *Solo para mí* no la envía a nadie. *Modificar* ajusta el nombre, el color, el volumen y quién lo oye: tu canal, o un canal, un rol o una persona a quien susurrarlo. Estos sonidos son independientes de los del PC.

**Susurrar**: toca a una persona o un canal y luego *Susurrar*. Aparece una barra violeta encima del micrófono: mantenla pulsada para hablar; el **+** añade personas, canales o roles. Cuando alguien te susurra, te propone responder. Tu rol necesita el permiso `whisper`.

El teléfono tiene su propia identidad: para el servidor es una persona más, a la que hay que dar sus roles.

Un atajo del teléfono en las **teclas de volumen** (linterna o cámara con doble pulsación) puede no responder mientras Riftcom está conectado: Honor y Huawei, por ejemplo, reservan entonces esas teclas para ajustar el sonido, como durante una llamada o con música. Vuelve en cuanto sales del servidor.

**Actualizaciones**: la aplicación pregunta a GitHub, al abrirse y como máximo una vez por hora, si hay una versión nueva. La muestra en *Mis servidores* y *Ajustes*, y no instala nada sin tu permiso. Tiene su propia numeración: consulta su [registro de cambios](https://github.com/caterkiller2006/riftcom/blob/main/apps/android/CHANGELOG.md) (en francés).

### Servidor en línea de comandos

    set RIFTCOM_PASSWORD=mysecret             (PowerShell: $env:RIFTCOM_PASSWORD="mysecret")
    riftcom-server                            (o --no-password para un servidor abierto; --help para ver todo)
    riftcom-server token commissioner         (crea una clave de privilegio de un solo uso para el rol «commissioner»)

El registro muestra llegadas, salidas, cambios de canal, silenciar el micrófono o los auriculares, rechazos y bloqueos (horas en UTC). El contenido del chat solo aparece ahí si inicias el servidor
con `--log-chat`, y el contenido de los mensajes privados no aparece nunca.

## Usar el cliente

### Canales, chat y estado

Haz clic en un canal para entrar en él; clic derecho para ver más acciones. El chat es el del canal en el que estás. Los botones de abajo silencian tu micrófono y tus auriculares (el servidor
lo ve: aparece un icono junto a tu nombre). Si un canal está protegido con contraseña, se pide al entrar (un candado lo indica).
El **volumen de cada persona** (de 0 a 200 %) se ajusta en el inspector, a la derecha, y se recuerda en este ordenador. Al 200 %, se la oye aproximadamente el doble de fuerte.

**Sonidos de eventos** (Ajustes → *Sonidos*): entrar en un canal, llegada o salida de alguien en tu canal, desconexión y mensaje privado (desactivado al principio). Cuatro estilos a elegir, un volumen aparte y tu propio archivo en lugar de cualquier sonido (5 segundos como máximo). Un grupo movido de golpe solo produce un sonido, y nada suena con el sonido cortado.
Si alguien **te silencia en su equipo**, se te avisa (icono y mensaje); solo lo sabes tú, el servidor no guarda nada.

**Soundboard** (menú *Soundboard*): una cuadrícula de botones, de 1 × 1 a 8 × 8. Cada casilla tiene un nombre, un color, un sonido (WAV, MP3… 30 segundos como máximo, o 5 minutos con el permiso `long_sounds`), un volumen, una tecla que también funciona en el juego y su **destino**: tu canal o uno de tus perfiles Whisper. El micrófono se corta durante el sonido, salvo que desmarques la opción en la casilla. Un clic en una casilla envía el sonido; la tecla es opcional. *Escuchar solo yo* no lo envía a nadie; *Stop* lo detiene todo. Un solo sonido a la vez. Con *Modificar* configuras las casillas y puedes exportar o importar la cuadrícula, con los sonidos pero **sin las teclas**. El menú solo aparece si tu rol tiene el permiso `soundboard`. Con el micrófono cortado o silenciado por un administrador, no puedes enviar nada.

**Varias conexiones a la vez**: el botón **+**, junto al nombre del servidor, abre una pestaña nueva, hacia otro servidor o hacia el mismo. Ocho pestañas como máximo. Cada pestaña tiene su canal y su chat. **Tu micrófono solo habla en la pestaña activa** (la que lleva el micrófono verde); sigues oyendo las otras, al volumen que elijas arriba a la derecha. Los susurros y los anuncios conservan su volumen normal. Arrastra una pestaña para cambiar el orden. Para cambiar de pestaña, haz clic en ella o elige una tecla (Ajustes → *Atajos de teclado*), que también funciona en el juego. Los susurros y el soundboard salen de la pestaña activa; cortar el micrófono o los auriculares solo afecta a esa pestaña. En las otras, un altavoz indica que alguien habla y un punto azul, un mensaje nuevo. El micrófono y los auriculares se cortan pestaña por pestaña: el icono tachado se ve en cada pestaña afectada.

Para conectarte **dos veces al mismo servidor**, tu rol necesita el permiso `double_connection`. Dos conexiones como máximo por servidor. Los demás te ven entonces dos veces, con un pequeño **2** en la segunda línea; no te oyes a ti mismo. Cada conexión ocupa una plaza en el servidor. Un baneo o un silencio vale para las dos; una expulsión o un traslado, solo para la línea indicada. El servidor no distingue un ordenador de dos: con este permiso, la misma identidad también puede usarse en dos ordenadores.

### Modo de transmisión, micrófono y atajos (Ajustes)

- **Detección de voz** (umbral ajustable con una barra de nivel) o **push-to-talk**: una tecla, una combinación de teclas (hasta 4) o un botón del ratón (del 3 al 5).
  Funciona incluso con un juego en primer plano. Si el juego se ejecuta «como administrador», ejecuta también Riftcom como administrador.
- **Nivel del micrófono** (0 a 300 %) y **reducción de ruido** (calculada en tu ordenador, desactivada por defecto): vista previa en directo mientras ajustas, «Cancelar» restablece el estado anterior.
- **Cancelación de eco** (desactivada por defecto): si escuchas por altavoces, quita de tu micrófono las voces y los sonidos que reproduce Riftcom. No actúa sobre el sonido de los juegos ni de otros programas; con auriculares, déjala desactivada.
- **Atajos para silenciar el micrófono y ensordecer (auriculares)**, con una tecla o una combinación. Una misma combinación solo puede usarse para una acción; los nombres de las teclas siguen la distribución de tu teclado (AZERTY incluido).
- **Reconexión automática**: si el servidor deja de responder durante 8 segundos, Riftcom lo reintenta solo (con esperas crecientes), te devuelve a tu canal con tu estado de silencio y se detiene si
  la contraseña o la identidad del servidor han cambiado. El botón «Cancelar» del aviso amarillo abandona el intento.

### Apodo, avatar e identidad

Haz clic en tu nombre (abajo) para **cambiar de apodo**, y en «Cambiar el avatar» del inspector para elegir uno (PNG, JPEG o WebP) y encuadrarlo. También se elige en los Ajustes, incluso sin estar conectado. El avatar se guarda **solo en la memoria del servidor**
y desaparece cuando te vas. El apodo escrito en la pantalla de conexión tiene prioridad en cada conexión, salvo que un administrador te haya impuesto uno.

Tu **identidad** es una clave creada en el primer inicio: `identity.key`. Lleva tus roles y demuestra quién eres: **haz una copia de seguridad y no la compartas nunca**, y cópiala para cambiar de ordenador.
Los roles, los vetos y los apodos impuestos están ligados a ella: cambiar de apodo, de dirección o de PC sin ella no esquiva nada.

### Susurros y anuncios forzados

Menú **Whisper**. Un **perfil** une una **tecla** (a tu elección) con unos **destinatarios**: usuarios, canales o roles. Mientras mantienes la tecla pulsada, tu voz va
hacia ellos **en lugar de** a tu canal; vuelve al canal en cuanto sueltas. Puedes tener 8 perfiles, cada uno con una tecla distinta (y distinta de la del push-to-talk).
- Los destinatarios se recuerdan por **identificador**: apodo cambiado, canal renombrado, reconexión… el perfil los sigue. Un destinatario ausente aparece atenuado pero se conserva. Son propios de cada servidor.
- Necesitas el permiso `whisper`. Un **anuncio forzado** necesita además `whisper_forced`: se oye **incluso con los auriculares silenciados**, incluso si la persona ha silenciado tu transmisor en su equipo,
  y aparece como un **aviso dentro de la aplicación** («Anuncio — Director de carrera Marc»), nunca como una ventana sobre un juego. El volumen local del emisor se ignora: el anuncio se oye como mínimo al 100 %.
- Cuando alguien te susurra, su avatar aparece **rodeado del color de su rol** en la lista y se muestra un altavoz junto a su nombre (un megáfono para un anuncio forzado). Solo lo ven los destinatarios.
- **Atajos**: clic derecho en un usuario, un rol o un canal → «Susurrar a…» para añadirlo a un perfil o crear un perfil. **Ctrl + clic** añade a una persona a la selección, **Mayús + clic** selecciona un intervalo:
  haz clic derecho en la selección (o en un canal, para «las personas presentes») para añadir a todos de una vez (16 destinatarios por perfil como máximo).
- **Compartir tus perfiles**: sección «Compartir mis perfiles» del menú Whisper. El archivo exportado contiene los nombres, la opción «anuncio forzado» y los destinatarios **del servidor actual**, **nunca las teclas**;
  tu amigo lo importa, elige sus propias teclas y no se sobrescribe nada (un nombre repetido pasa a ser «Nombre (2)»). Útil entre personas del mismo servidor.

### Mensajes privados

Doble clic en un usuario, o clic derecho → «Enviar un mensaje privado…». Cada conversación tiene su propia **pestaña**. El servidor **retransmite sin guardar nada** y nunca escribe el contenido en su registro;
el historial solo vive en la aplicación durante la sesión (desaparece al cerrar la pestaña, al desconectarte o al cambiar de servidor).
Para ser sinceros: el cifrado va de cada cliente al servidor, **no es de extremo a extremo**: no lo uses para nada que deba quedar en secreto ni siquiera para el administrador del servidor.

### Server Hub

La lista de tus servidores (nombre, dirección, apodo opcional). Un servidor puede tener su **contraseña recordada**: se guarda en el **almacén de credenciales de Windows**, nunca en los ajustes de Riftcom.
Un **servidor favorito** (estrella) puede abrirse automáticamente al iniciar. Si el almacén se niega o no encuentra la contraseña, la aplicación lo explica y te deja escribirla de nuevo.

- **Añadir un servidor desde la pantalla de conexión directa**: el botón *Guardar este servidor en el Server Hub…* abre el Hub con el formulario ya relleno (dirección, apodo, contraseña escrita).
  No se guarda nada hasta que confirmes; la contraseña, si la conservas, va al almacén de Windows.
- **Cambiar de servidor desde el Hub**: «Conectarse» está disponible aunque estés conectado a otro servidor. Riftcom te avisa de que te desconectará del servidor actual y cambia en un solo paso.
- **Ordenar**: arrastra una fila hacia arriba o hacia abajo. El orden se recuerda.
- **Nombre e icono**: el Hub, las pestañas y la lista de canales muestran los del servidor, incluso sin conexión en el Hub. Si tú mismo pones un nombre a un servidor, se muestra el tuyo. El banner se oculta en los Ajustes.

### Área de notificaciones

«Minimizar al área de notificaciones» (o, si así lo configuras, el botón de cerrar de la ventana) oculta la ventana **sin desconectarte**: la voz, el push-to-talk y los susurros siguen funcionando. Clic derecho en el icono: Abrir / Salir.

### Idioma

Ajustes → Idioma: automático (idioma de Windows), francés, inglés, español, italiano o alemán. Los apodos, los nombres de canales y de roles y los mensajes **nunca** se traducen.
Se añaden más idiomas con un simple archivo de diccionario (`ui/lang/`, consulta el README correspondiente en el código fuente).

## Alojar un servidor

### Roles y permisos

Un **rol** agrupa permisos y tiene una **prioridad** (de 1 a 1000; cuanto más alta, más poder). Regla de oro: **solo puedes actuar sobre personas o roles con una prioridad estrictamente inferior a la tuya**, y solo puedes conceder
permisos que tú mismo tengas. El servidor lo decide todo: la interfaz solo le envía solicitudes.

| Permiso | Permite |
|---|---|
| `kick` / `ban` | expulsar / vetar una identidad |
| `rename_users` | imponer un apodo, quitar un avatar |
| `manage_groups` | crear y editar roles, asignarlos, crear claves de privilegio |
| `manage_channels` | crear, mover y eliminar canales, importar / exportar la lista |
| `whisper` / `whisper_forced` | susurrar / hacer anuncios forzados |
| `bypass_channel_access` | entrar en los canales reservados a ciertos roles |
| `move_users` / `mute_users` | mover a la fuerza / silenciar |
| `edit_welcome` | modificar el mensaje de bienvenida |
| `soundboard` | usar el soundboard: mostrar su menú y enviar sonidos |
| `long_sounds` | enviar con el soundboard sonidos de más de 30 segundos, 5 minutos como máximo |
| `double_connection` | abrir una segunda conexión al mismo servidor, en otra pestaña |
| `edit_server` | personalizar el servidor: nombre, icono, banner, número de plazas |
| `reserved_slot` | entrar cuando solo quedan plazas reservadas |
| `*` | todos los permisos, incluidos los que se añadan más adelante |

- **Ser administrador**: la clave de privilegio del primer inicio. Para dar un rol a otra persona: Admin Node → *Claves e importación/exportación*, o `riftcom-server token <rol>`,
  o, una vez asignado el rol, desde el inspector o con un clic derecho. Una clave (`RFC-…`) es de un solo uso y se muestra una única vez.
- **Darte roles a ti mismo**: un administrador puede darse roles de menor prioridad (pilotos, equipo A…) y quitárselos, lo que le permite usar esos roles en las listas de susurro. No puede quitarse su propio rol de administrador
  ni quitar un rol a otro administrador (añadirlo sí).
- **Rol mostrado**: junto a un apodo aparece el rol de mayor prioridad. En caso de empate, el que da más permisos y, después, el primero por orden alfabético.
- **Nombre y color del rol de administrador**: un administrador con todos los permisos puede renombrar y cambiar el color de **cualquier** rol, incluido el suyo («Almirante», «Jefazo»…). Su prioridad y sus derechos quedan congelados.
- **Colores legibles**: si el color de un rol es demasiado parecido al fondo del tema (casi negro sobre oscuro, pastel sobre claro), el **texto** de su nombre se aclara o se oscurece automáticamente; el punto conserva el color real.
- Siempre hay al menos un rol con todos los derechos. Eliminar un rol lo quita al instante a quienes lo tenían, y un rol que aún esté reservado por un canal no se puede eliminar.

### Admin Node (en el cliente)

La entrada **Admin Node** solo aparece para quien tenga `manage_channels` (pestaña *Canales*), `manage_groups` (pestaña *Roles y permisos*), `ban` (pestaña *Vetados*), `edit_welcome` (pestaña *Mensaje de bienvenida*), `edit_server` (pestaña *Servidor*). Para añadir un canal sin abrirlo: **clic derecho** en la lista de canales → «Nuevo canal…», o en un canal → «Añadir un subcanal…» (`manage_channels`).
- **Canales**: crear (en la raíz o bajo otro canal, hasta 8 niveles), renombrar, fijar plazas y tasa de bits, subir / bajar, anidar bajo un canal o sacarlo, eliminar, elegir el **canal de llegada**,
  reservar a roles, fijar o quitar una contraseña. Las contraseñas de los canales se **guardan con hash**: nadie puede volver a leerlas, ni siquiera un administrador. El número de un canal eliminado no se reutiliza nunca.
  No se puede eliminar el canal de llegada ni un canal que tenga subcanales; al eliminar un canal, sus ocupantes pasan al canal de llegada.
- **Roles**: crear, editar (nombre mostrado, color, prioridad, permisos), eliminar. Botones «Silenciar / Devolver la palabra» para silenciar a los miembros de un rol.
- **Vetos**: lista (apodo, motivo, autor, fecha) y «Levantar el veto».
- **Claves e importación/exportación**: crear una clave de privilegio para un rol; exportar o importar la lista de canales como JSON (véase más abajo).
- **Mensaje de bienvenida** (`edit_welcome`): texto que se muestra a cada persona al conectarse, en el chat o en una ventana que se cierra. `{pseudo}` se sustituye por el apodo de la persona; un texto vacío retira el mensaje. 880 bytes como máximo. No se vuelve a mostrar tras una reconexión automática.
- **Servidor** (`edit_server`): el **nombre**, el **icono** y el **banner** que ven las personas conectadas, y el número de **plazas** (de 2 a 512). Algunas plazas pueden ser **reservadas**: cuando solo quedan esas, solo entran los roles con `reserved_slot`. Una conexión doble y una clave de API ocupan una plaza cada una; reducir el número de plazas no expulsa a nadie. Las imágenes se reducen antes de enviarlas. Para el banner, eliges la parte que se muestra (un marco cinco veces más ancho que alto, idealmente 1200 × 240). El banner puede abrir una página web: su dirección se muestra completa y se confirma antes.

### Moderación: mover y silenciar

- **Mover** (`move_users`): selecciona a una o más personas (Ctrl / Mayús + clic) y después «Mover…», o arrástralas a un canal, o clic derecho en un canal → «Mover aquí» / «Mover un rol aquí».
  El traslado es **forzoso**: se ignoran la contraseña, el rol requerido y el número de plazas. Cada persona recibe un aviso.
- **Silenciar** (`mute_users`): una persona, todos los ocupantes de un canal o todos los miembros conectados de un rol. Oyen a los demás y saben por qué no se les oye. El silencio sigue a la **identidad**
  (reconectarse no lo levanta), pero no sobrevive a un reinicio del servidor.
- **Dar o quitar un rol a varias personas** (`manage_groups`): en los mismos lugares (clic derecho en la selección, en un canal o en una persona). El servidor vuelve a comprobar cada solicitud y te dice a cuántas personas ha afectado.
- En todos los casos, las personas de rango igual o superior se ignoran, y el resumen lo indica.

### Archivos del servidor y edición manual

Carpeta de datos: `%APPDATA%\Riftcom Server` (instalación de la aplicación) o `C:\Riftcom\data` (scripts antiguos). En Linux: `/var/lib/riftcom/<nombre>`, o el volumen `/data` con Docker.
- `riftcom_channels.json` — canales (subcanales en `children`, `max_users`, `bitrate_kbps`, `default_channel`, protección con `access.password` y `access.groups`).
  Cualquier campo desconocido se rechaza para detectar erratas; una contraseña escrita en claro a mano se sigue aceptando y se convierte en hash en el primer guardado de la aplicación.
- `riftcom_groups.json` — roles, prioridades, permisos (editable desde el Admin Node).
- `riftcom_welcome.json` — mensaje de bienvenida (editable desde el Admin Node).
- `riftcom_profile.json`, `riftcom_icon.img`, `riftcom_banner.img` — nombre, plazas, enlace e imágenes del servidor (editables desde el Admin Node).
- `riftcom_identities.json` — quién tiene qué roles, apodos impuestos, vetos. Se puede editar **con el servidor en marcha**: se vuelve a leer en cada cambio, las personas conectadas se actualizan al instante
  y un JSON no válido deja el estado anterior intacto (el registro lo indica).
- `riftcom_tokens.json` — claves de privilegio pendientes (nunca se guardan en claro).
- `server_settings.json` — puerto, contraseña del servidor (**en claro**: no la compartas).
- `logs\riftcom_server.log` — el registro del servidor de la aplicación, con la fecha (UTC) en cada línea. Véase «Registros» más abajo.
- `servers\2`, `servers\3`… — los demás servidores de la aplicación, con los mismos archivos en cada carpeta. Un servidor quitado se conserva en `servers\removed-…`.

### Registros

La aplicación de servidor escribe su registro en `logs\` (dentro de la carpeta de datos). El botón **Abrir la carpeta de registros** del panel de control lleva directamente allí.
**La rotación es automática**: cuando `riftcom_server.log` alcanza los 5 MB pasa a llamarse `riftcom_server.log.1` (los anteriores se desplazan); se conservan 5 archivos como máximo y se borran los más antiguos.
Los registros nunca superan, por tanto, los **30 MB** (6 archivos). El contenido del chat y de los mensajes privados no figura en ellos. Las llamadas a la API se anotan con el nombre de la clave.

### Exportar / importar canales en JSON

Admin Node → *Claves e importación/exportación* (permiso `manage_channels`). El formato es el de `riftcom_channels.json`, con estas comodidades:
- `id` es opcional; los canales se reconocen por su **ruta de nombres** (`Carrera › Pit A`); un campo ausente toma su valor por defecto; `"default": true` marca el canal de llegada;
- `access.password` puede escribirse en claro (el servidor le aplica el hash); **sin** contraseña en el archivo, se **conserva** la anterior; la exportación solo incluye las contraseñas (con hash) si se pide, y esa exportación es un secreto;
- los roles de acceso (`access.groups`) son siempre los del archivo y deben existir;
- **Combinar** crea y actualiza sin eliminar nada; **Reemplazar** elimina además los canales que no están en el archivo;
- **todo o nada**: un solo error y no se modifica nada, el mensaje indica dónde. Un archivo pesa 96 KB como máximo.

## Automatización: `riftcom-ctl` y API REST

Para una cuenta de «programa», creas un rol (el rol `api` existe por defecto en un servidor nuevo, solo con el permiso `manage_channels`; añade lo que necesites) y le das una clave de privilegio.
**El servidor vuelve a comprobar cada acción** según los derechos del rol: la API no tiene ningún poder propio.

### `riftcom-ctl` (línea de comandos)

    riftcom-ctl srv.example.com:9987 --password SECRET --token RFC-XXXX-XXXX-XXXX-XXXX --fingerprint AAAA-BBBB-... whoami
    riftcom-ctl srv.example.com:9987 --password SECRET --fingerprint AAAA-... channels export channels.json
    riftcom-ctl srv.example.com:9987 --password SECRET --fingerprint AAAA-... channels import channels.json --replace
    riftcom-ctl srv.example.com:9987 --password SECRET --fingerprint AAAA-... token create commissioner

La herramienta guarda su propia identidad en `riftcom_api.key` (protégela como una contraseña: lleva el rol). **La huella digital del servidor debe indicarse la primera vez** (`--fingerprint`) y nunca se acepta
automáticamente si cambia. La contraseña también puede venir de la variable `RIFTCOM_PASSWORD`. Código de salida 0 = éxito.

### API REST (HTTPS)

**En la aplicación de servidor de Windows (recomendado)**: panel de control → tarjeta **API REST (HTTPS)**.
1. Marca *Activar la API* (puerto TCP 8443 por defecto; *Accesible desde la red* la abre a toda la red, si no solo este ordenador puede usarla) y después *Aplicar*.
2. La aplicación se conecta sola al servidor local. **Cada clave tiene su propia conexión**: su **nombre pasa a ser su apodo** en el servidor y el **rol** que elijas fija sus derechos.
3. *Crear una clave* para cada programa que llame: dale un nombre (por ejemplo `sms`) y elige su rol (`api` por defecto: gestión de canales y nada más). Se muestra **una sola vez** (solo se conserva su huella digital) y se puede revocar con un clic.
   Para derechos particulares, **crea primero un rol** en el Admin Node (`api_sms`, por ejemplo): aparecerá entonces en la lista. El registro del servidor dirá «API “sms” GET /v1/channels -> 200», y la lista de usuarios conectados mostrará «sms» con su rol.
   Un punto verde junto a cada clave indica que su conexión con el servidor funciona; si no, se muestra el motivo (rol eliminado, conexión perdida…).
4. Se muestra la **huella digital del certificado HTTPS**: los clientes deben comprobarla o fijarla.

Red abierta: abre también el puerto TCP en el firewall de Windows (la aplicación solo gestiona la regla UDP de la voz). Si el puerto TCP ya está ocupado, se conserva el ajuste anterior y se explica el error.

**Independiente (`riftcom-api`)**:

    riftcom-server token api                      (clave de privilegio para la primera conexión del servicio)
    riftcom-api key new my-site                   (clave de API para un programa que llama, se muestra una sola vez)
    riftcom-api myserver.com:9987 --password SECRET --token RFC-XXXX-... --fingerprint AAAA-BBBB-... --self-signed --listen 127.0.0.1:8443

HTTPS viene integrado: `--cert` / `--key` para un certificado existente (Let's Encrypt, por ejemplo), o `--self-signed` (se muestra la huella digital SHA-256: fíjala con `curl --pinnedpubkey` o `--cacert riftcom_api_cert.pem`).
Por defecto el servicio solo escucha en `127.0.0.1`; no hay HTTP sin cifrar. Si se pierde la conexión con el servidor Riftcom, el servicio se detiene: reinícialo con una tarea programada.

**Autenticación**: `Authorization: Bearer RFA-…` en cada solicitud (si no, 401). Una clave por programa, revocable; el registro indica qué clave hizo qué, nunca el contenido de las solicitudes.

**Rutas** (JSON; `{id}` = número de canal; un usuario se designa por su número de sesión o por su identificador hexadecimal estable de 16 caracteres):

| Método y ruta | Función |
|---|---|
| `GET /v1/me` | los roles y permisos del servicio, versión del servidor |
| `GET /v1/channels`, `GET /v1/channels/{id}` | canales (árbol por `parent`, roles de acceso, ocupantes) |
| `POST /v1/channels` | crear: `name`, `parent` (número o `null`), `max_users`, `bitrate_kbps`, `password`, `groups` |
| `PATCH /v1/channels/{id}` | modificar (campos opcionales; `password: null` quita la protección) |
| `POST /v1/channels/{id}/move` | `{ "parent": n \| null, "index": k }` |
| `POST /v1/channels/{id}/default` | canal de llegada |
| `DELETE /v1/channels/{id}` | eliminar |
| `GET /v1/channels/export[?passwords=true]`, `POST /v1/channels/import[?replace=true]` | lista JSON completa (mismas reglas que el Admin Node: todo o nada) |
| `GET /v1/users` | usuarios conectados, con sus roles |
| `POST /v1/users/{u}/roles` `{ "role": … }`, `DELETE /v1/users/{u}/roles/{role}` | dar / quitar un rol |
| `POST /v1/users/{u}/move` `{ "channel": n }` | mover |
| `GET /v1/roles`, `POST /v1/roles`, `PATCH /v1/roles/{name}`, `DELETE /v1/roles/{name}` | roles (`permissions` visible con `manage_groups`) |
| `POST /v1/tokens` `{ "role": … }` | clave de privilegio de un solo uso |

Las «categorías» son canales que contienen otros. Códigos: 200/201 éxito; 400 solicitud mal formada; 401 clave no válida; 403 derechos insuficientes; 404 desconocido; 409 ya existe;
422 valor rechazado por el servidor (el mensaje lo explica); 503/504 servidor inaccesible. Los comandos se ejecutan **de uno en uno**. Las contraseñas de los canales no se devuelven nunca.

    curl --cacert riftcom_api_cert.pem -H "Authorization: Bearer $KEY" https://127.0.0.1:8443/v1/channels
    curl --cacert riftcom_api_cert.pem -H "Authorization: Bearer $KEY" -H "Content-Type: application/json" \
         -d '{"name":"Pit A","parent":7,"max_users":4,"groups":["commissioner"]}' https://127.0.0.1:8443/v1/channels

*Limitación conocida*: las listas de susurro son ajustes propios de cada cliente, el servidor no las conoce: la API no puede ni leerlas ni modificarlas (se comparten mediante exportación / importación, véase más arriba).

## Personalización: temas y disposición

### Disposición

- **Menú izquierdo reducido a iconos**: botón «Contraer el menú» al final del menú (el mismo botón lo vuelve a abrir).
- **Panel derecho (inspector) ocultable**: botón a la derecha de la barra superior.
- **Cambiar el tamaño con el ratón**: arrastra el borde entre el menú y el contenido, entre la lista de canales y el chat, y entre el chat y el inspector. **Doble clic**: tamaño original.
  Con el teclado: selecciona un separador (Tab) y usa las flechas izquierda / derecha (Mayús: paso mayor). Si arrastras el menú por debajo de 130 px, se reduce a iconos.

Estas opciones se recuerdan en el ordenador.

### Temas

Ajustes → **Tema**, con vista previa instantánea («Cancelar» vuelve al tema guardado). Se incluyen cuatro temas: **Riftcom sombre** (original), **Cendre** (gris suave, azul acero), **Indigo** (carbón, acento índigo) y **Clair** (claro). Los nombres de los temas no se traducen.
Los colores de estado (verde conectado, ámbar advertencia, rojo error) conservan su significado en todos los temas.

**Crear un tema** (basta un editor de texto: sin herramientas, sin compilación):

1. Ajustes → **Carpeta de temas** (o, a mano, la carpeta `themes` junto a `settings.json`, en `%APPDATA%\Riftcom`).
2. Crea dentro una carpeta (letras minúsculas, cifras, `-` o `_`; por ejemplo `mi-tema`) que contenga:
   - `theme.css` — los colores (usa como modelo `themes/riftcom-sombre/theme.css`, incluido con la aplicación);
   - `theme.json` (opcional): `{ "name": "Mi tema", "author": "Yo", "scheme": "dark" }` (`scheme`: `dark` o `light`, para las casillas, menús y barras de desplazamiento nativos).
3. Vuelve a abrir los Ajustes: el tema aparece en la lista.

`theme.css` redefine variables en `:root`. Un color se escribe como **tres números «R G B»** separados por espacios (`--accent: 88 101 242;`). Cualquier variable no redefinida conserva el valor del tema original.

| Variable | Función |
|---|---|
| `--bg-base`, `--bg-surface`, `--bg-elevated`, `--bg-hover` | fondo de la página, de los paneles y barras, de los elementos elevados (campos, tarjetas), al pasar el ratón |
| `--border-subtle`, `--border-strong` | bordes finos / marcados |
| `--text-1`, `--text-2`, `--text-2b`, `--text-3`, `--text-4`, `--text-5` | texto, del más fuerte al más discreto; `--level-off`: barra de nivel apagada |
| `--accent` | botones sólidos; `--accent-soft`: tintes (fondos claros, bordes, anillos); `--accent-text`, `--accent-text-hi`: texto de acento; `--on-accent`: texto sobre el acento |
| `--ok`, `--err`, `--warn`, `--violet` (y su variante `-hi`) | tonos de texto de los estados (verde, rojo, ámbar, violeta) |
| `--font-sans`, `--font-mono` | fuentes |
| `--nav-w`, `--list-w`, `--insp-w` | anchuras iniciales del menú, de la lista de canales y del inspector |

`theme.css` también puede contener cualquier regla CSS para ir más lejos (mira la última regla del tema Indigo, que hace sólido el botón de navegación activo).

**Seguridad**: un tema es CSS, nunca código: no puede ejecutar un script ni conectarse a Internet. Sin embargo, sí puede cambiar el aspecto de cualquier elemento:
**instala solo temas de personas de confianza**.

## Archivos que conviene guardar

| Archivo | Dónde | Para qué |
|---|---|---|
| `identity.key` | `%APPDATA%\Riftcom` (cliente) | tu identidad y tus roles. **No la compartas nunca.** Para cambiar de PC, cópiala. |
| `riftcom_server.key` | carpeta de datos del servidor | la identidad del servidor: sin ella, cada cliente ve una **huella digital distinta** y las identidades (roles, vetos) dejan de reconocerse. **Haz una copia, no la compartas nunca.** |
| `riftcom_channels.json`, `riftcom_groups.json`, `riftcom_identities.json`, `riftcom_welcome.json`, `riftcom_profile.json`, `riftcom_icon.img`, `riftcom_banner.img` | carpeta de datos del servidor | canales, roles, quién tiene qué, vetos, mensaje de bienvenida, nombre e imágenes del servidor. |
| `riftcom_api_<nombre>_<…>.key` | carpeta de datos del servidor | identidad de cada clave de API de la aplicación de servidor (lleva su rol: es secreta; se elimina al quitar la clave). `riftcom_api.key` es la que usan `riftcom-ctl` / `riftcom-api` independiente. |
| `settings.json`, `known_servers.txt`, `volumes.json`, `sounds\`, `soundboard.json`, `soundboard\` | `%APPDATA%\Riftcom` (cliente) | ajustes, huellas digitales de confianza y volumen elegido para cada persona; sonidos propios; cuadrícula y sonidos del soundboard. No se guarda ninguna contraseña ahí. |

Desinstalar **nunca** elimina estas carpetas.

## Seguridad

**Qué está protegido**
- La voz, los apodos y las contraseñas van **cifrados y autenticados** (ChaCha20-Poly1305), con claves por sesión y **confidencialidad directa**: una grabación del tráfico sigue siendo ilegible aunque la clave del servidor se filtre más tarde.
- La **suplantación del servidor** se detecta gracias a la huella digital fijada; la contraseña solo se envía tras la verificación.
- Los paquetes falsificados, reenviados o de origen desconocido se ignoran. Intentos de contraseña: dirección bloqueada 60 segundos tras 5 fallos. El servidor nunca responde a paquetes no válidos y sus respuestas son más pequeñas que las solicitudes (sin amplificación).
- Ninguna contraseña de servidor se escribe en los ajustes del cliente; las que decides recordar van al almacén de Windows. Las contraseñas de los canales se guardan con hash (PBKDF2-SHA256).

**Qué no está (todavía) protegido**
- Un observador de la red puede adivinar *cuándo* habla alguien y el tamaño de los paquetes (inherente al Opus de tasa de bits variable).
- En la primerísima conexión, si no se compara la huella digital, un atacante activo presente en ese preciso instante puede interponerse: **compara siempre la huella digital**.
- Los mensajes privados no están cifrados de extremo a extremo (véase más arriba).
- El decodificador Opus es `unsafe-libopus` (la libopus oficial traducida a Rust: mismo flujo de audio, nada que instalar). Está previsto pasar a la libopus original antes de una distribución amplia.
- La aplicación de servidor guarda la contraseña del servidor **en claro** en `server_settings.json`: protege esa carpeta.

## Versiones y actualizaciones

- Numeración `0.<hito>.<corrección>`. El **protocolo de red** tiene su propio número (hoy 10): un cliente y un servidor solo se entienden si coincide.
- Ante otra versión, la aplicación muestra «servidor demasiado antiguo: actualízalo» o «servidor más reciente: actualiza tu cliente» en lugar de quedarse callada.
- **Actualiza siempre el servidor antes que los clientes.** La versión del cliente se muestra bajo el logotipo (al pasar el ratón: versión del protocolo), la del servidor en el encabezado.
- Para actualizar, pulsa *Actualizar* en el cliente (a partir de la 0.27.0) o en la aplicación de servidor (a partir de la 0.28.0), o ejecuta el nuevo instalador: tus datos no se tocan.
- **Aviso de nueva versión**: al iniciar (como máximo una vez por hora), y después una vez al día mientras siga abierto, el cliente pregunta a GitHub cuál es la última versión publicada.
  Si es más reciente, un **aviso dentro de la aplicación** (nunca una ventana sobre tu juego) ofrece *Actualizar*, *Omitir esta versión* o *Más tarde*.
  En Windows, *Actualizar* descarga el instalador, comprueba su firma y después cierra, instala y reinicia la aplicación. Si estás conectado a un servidor, nada se interrumpe hasta que pulses *Instalar y reiniciar*. Si algo falla, el botón *Descargar* abre la página de la versión.
  No se envía ninguna información sobre ti y no se instala nada sin tu consentimiento. Ajustes → *Avisar cuando haya una nueva versión disponible* para desactivarlo, o *Comprobar ahora* para probarlo a demanda. La respuesta se abre en una ventana de la aplicación.
- **La aplicación de servidor también avisa**: un aviso en la parte superior del panel de control (*Actualizar* / *Omitir esta versión* / *Más tarde*). Una vez descargado y verificado el instalador, muestra **cuántas personas están conectadas** y espera tu confirmación antes de interrumpir el servidor; si no hay nadie, instala directamente. El servidor se reinicia solo y después los clientes se vuelven a conectar. Como el servidor funciona durante semanas sin abrirse, vuelve a comprobarlo cada hora si ha pasado un día desde la última llamada a GitHub. La casilla está en los ajustes del panel y se aplica al instante, sin reiniciar el servidor. El servidor de línea de comandos no comprueba nada.
- ¿Vienes de **OpenVox** (el antiguo nombre del proyecto)? En el primer inicio, Riftcom **copia** (sin borrar nada) la identidad, los ajustes, los servidores conocidos y, en el servidor, la clave, los canales, los roles y las identidades: la huella digital y los roles se conservan.
  Los instaladores desinstalan OpenVox. Cuando todo funcione, puedes borrar a mano `%APPDATA%\OpenVox` y `%APPDATA%\OpenVox Server` (guarda antes `identity.key` y `openvox_server.key`).

## Solución de problemas

- **Nadie consigue conectarse al servidor**: firewall (regla UDP de Riftcom Server; botón «Reparar la regla»), redirección de puertos del router, puerto correcto, contraseña correcta. El registro del servidor indica por qué se rechaza a un cliente.
- **«No oigo nada» / «nadie me oye»**: elige el dispositivo correcto en Ajustes, comprueba que Windows permite el micrófono y que tu umbral de voz no es demasiado alto (la barra verde debe superar la marca naranja).
- **El push-to-talk no funciona en un juego**: ejecuta Riftcom como administrador si el juego lo está.
- **El antivirus marca el instalador del servidor** («Trojan» o similar): es un *falso positivo*, habitual en un programa nuevo sin firmar que abre el firewall, se inicia con Windows y no tiene ventana. Riftcom no usa ni PowerShell ni comandos codificados.
  Puedes notificar el archivo a Microsoft (<https://www.microsoft.com/wdsi/filesubmission>, «Software developer») o excluir `%LOCALAPPDATA%\Riftcom Server`. La verdadera solución es firmar el ejecutable.
- **La contraseña recordada no funciona**: la aplicación te dice si el almacén de Windows la rechaza o no encuentra nada; escribe la contraseña de nuevo.
- **«Huella digital distinta»**: el servidor ha cambiado (reinstalado sin su `riftcom_server.key`) o alguien está interceptando. Acepta solo tras comprobarlo con el administrador; debes escribir `REEMPLAZAR` para confirmar.

## Compilar desde el código fuente

Requisitos (Windows): Rust, herramientas de compilación C++ de Visual Studio, `cargo install tauri-cli --locked` (WebView2 viene con Windows 11).

    cargo test                                        (pruebas de todo el proyecto)
    cargo build --release -p riftcom-server           (servidor de línea de comandos)
    docker build -t riftcom-server .                  (imagen Docker del servidor)
    cd apps\desktop        && cargo tauri build       (instalador del cliente: src-tauri\target\release\bundle\nsis\)
    cd apps\server-desktop && cargo tauri build       (instalador del servidor)

Estructura: `crates/protocol` (mensajes, cifrado), `crates/server`, `crates/client`, `crates/app` (motor de la aplicación de escritorio, sin interfaz), `crates/api` (`riftcom-api`),
`apps/desktop` y `apps/server-desktop` (aplicaciones Tauri 2, interfaz web en `ui/`). Cada aplicación tiene su propia carpeta `target`.
Para añadir un tema integrado: crea `apps/desktop/ui/themes/<id>/` (mismos archivos) y añádelo a `ui/themes/themes.js`; solo hace falta recompilar `ui/tailwind.css` (`npm run build:css`) si se añaden nuevas clases de Tailwind.
Las cabeceras de red y las etiquetas de cifrado conservan deliberadamente el antiguo nombre interno «OpenVox»: cambiarlas rompería las identidades existentes.
