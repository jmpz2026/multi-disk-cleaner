<p align="center">
  <img src="docs/img/banner.png" alt="Multi Disk Cleaner: un mapa del disco donde cada bloque indica si es seguro borrarlo, si hay que revisarlo o si no se debe tocar" width="100%" />
</p>

<p align="center">
  <img alt="Windows 10 y 11" src="https://img.shields.io/badge/Windows-10%20y%2011-14704F?style=for-the-badge&labelColor=12303F" />
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2021-F0B429?style=for-the-badge&logo=rust&logoColor=white&labelColor=12303F" />
  <a href="LICENSE"><img alt="Licencia GPL-3.0" src="https://img.shields.io/badge/licencia-GPL--3.0-14704F?style=for-the-badge&labelColor=12303F" /></a>
  <img alt="Estado: en desarrollo" src="https://img.shields.io/badge/estado-en%20desarrollo-A32E4A?style=for-the-badge&labelColor=12303F" />
</p>

<p align="center"><b>Español</b> · <a href="README.en.md">English</a></p>

Otros programas te enseñan qué ocupa espacio. **Multi Disk Cleaner te dice además qué puedes borrar**, qué pasa si lo borras y cómo se recupera.

> [!NOTE]
> El proyecto está en desarrollo. Ya escanea, clasifica y limpia, desde una ventana o desde la terminal. La ventana además busca duplicados, muestra qué cambió entre escaneos y puede explicar con IA lo que ninguna regla conoce.

## Cómo funciona

```mermaid
flowchart LR
    A[Escanea el disco] --> B[Clasifica con reglas]
    B --> C[Tú eliges y confirmas]
    C --> D[Comprueba que nada cambió]
    D --> E[Mueve a la Papelera]
```

Cada carpeta conocida recibe una de estas respuestas:

| | Qué significa | Ejemplo |
|---|---|---|
| 🟢 **Seguro** | Se vuelve a crear o a descargar | La caché de npm, o `node_modules` con su lockfile |
| 🟡 **Revisar** | Probablemente sobra, pero lo decides tú | Modelos de Ollama, entornos de Python |
| 🔴 **No tocar** | Perderías algo que no vuelve | El disco de Docker, jars de Maven instalados a mano |

Lo que ninguna regla reconoce se queda sin clasificar. Puedes pedir a una IA que te lo explique.

## Míralo en acción

**1. Pregunta qué se puede borrar.** Este comando solo lee.

<p align="center"><img src="docs/img/reglas.png" alt="Salida de mdc-rules: 0,83 GiB seguros, 0,06 GiB para revisar" width="850" /></p>

**2. Mira qué haría la limpieza.** Sin `--apply` es una simulación.

<p align="center"><img src="docs/img/simulacion.png" alt="Salida de mdc-clean: movería node_modules a la Papelera, 314 MiB" width="850" /></p>

<p align="center"><sub>Salida real sobre una carpeta de prueba, sin la primera línea de estadísticas. La terminal habla en inglés: <i>Safe</i> es seguro, <i>Review</i> es revisar y <i>Keep</i> es no tocar.</sub></p>

## Descárgalo

Baja `multi-disk-cleaner_<versión>_x64-setup.exe` de [Releases](https://github.com/jmpz2026/multi-disk-cleaner/releases). Se instala solo para tu usuario y no pide permiso de administrador.

**Windows mostrará un aviso de SmartScreen**, porque el instalador no tiene un certificado de Windows. Antes de abrirlo, comprueba que es el nuestro. Este comando debe dar el mismo valor que `SHA256SUMS.txt`, en la misma página:

```powershell
Get-FileHash .\multi-disk-cleaner_*_x64-setup.exe
```

Si coincide, pulsa **Más información** y después **Ejecutar de todas formas**.

Al desinstalar se conservan tus ajustes, el historial y el registro de acciones, salvo que marques la casilla para borrar los datos. Las claves de IA siguen en el Administrador de credenciales de Windows: bórralas antes desde el programa, o después desde ahí.

### Actualizaciones

Desde la versión 0.2.0, el programa mira en GitHub al abrirse si hay una versión nueva, y te avisa. No envía nada de tus discos. Puedes apagarlo en **Actualizaciones**, el botón de la flecha hacia abajo, y buscar solo cuando quieras.

No se descarga nada hasta que pulsas **Actualizar y reiniciar**. Antes de instalar, comprueba que el archivo lleva nuestra firma y es de la versión anunciada. No se actualiza durante un escaneo, una limpieza, una búsqueda o una respuesta de la IA.

La versión 0.1.0 no sabe actualizarse: instala la siguiente a mano.

## Compílalo

Necesitas Windows 10 u 11 y [Rust](https://rustup.rs) con las herramientas de compilación de C++. Para la ventana, también [Node.js](https://nodejs.org) 22 o posterior.

### Con ventana

```powershell
git clone https://github.com/jmpz2026/multi-disk-cleaner.git
cd multi-disk-cleaner
npm ci --prefix ui
npm run build --prefix ui
cargo build --release -p multi-disk-cleaner --features custom-protocol
.\target\release\multi-disk-cleaner
```

### Desde la terminal

```powershell
git clone https://github.com/jmpz2026/multi-disk-cleaner.git
cd multi-disk-cleaner
cargo build --release
cd target\release
```

| Quiero... | Comando |
|---|---|
| Ver qué ocupa espacio | `.\mdc-scan "C:\MisProyectos"` |
| Escanear un disco NTFS entero más rápido (pide permiso de administrador) | `.\mdc-scan C --fast` |
| Ver qué se puede borrar | `.\mdc-rules "C:\MisProyectos"` |
| Simular una limpieza | `.\mdc-clean "C:\MisProyectos" --rule node-modules-locked` |
| Limpiar de verdad | El mismo comando con `--apply` |

Después de `--rule` va el nombre de una regla propia, como los que muestra `mdc-rules`. Están todas en [`rules/`](rules); las de Winapp2 aún no se pueden limpiar desde aquí.

## Qué hace para no romper nada

- **Todo va a la Papelera.** Mover archivos allí no libera espacio hasta que la vacías, y eso siempre lo haces tú.
- **Si no cabe en la Papelera, no lo toca.** En nuestras pruebas, Windows borró para siempre y sin avisar lo que no cabía.
- **Vuelve a comprobar justo antes de mover.** Si un archivo cambió desde el escaneo, o la carpeta ahora es un enlace a otro sitio, la omite y te dice por qué.
- **Hay carpetas que ninguna regla puede tocar:** Windows, los programas instalados, tus claves y las carpetas de otros usuarios. Documentos, Escritorio y similares nunca se borran enteros.
- **Apunta cada acción** en `%LocalAppData%\MultiDiskCleaner\actions.jsonl`. Si no puede escribir ahí, no borra.

La excepción son los comandos oficiales, como `pip cache purge`, que se piden con `--command`. No usan la Papelera, y el programa lo avisa antes de ejecutarlos.

## Cambios y duplicados

Los dos están en la ventana.

- **Cambios** compara el escaneo con otro anterior de la misma unidad: qué creció, qué se redujo, qué es nuevo y qué ya no está. En tu equipo se guardan los últimos 20 escaneos por unidad, solo con carpetas de 50 MiB o más. Puedes borrar el historial cuando quieras.
- **Duplicados** encuentra archivos idénticos de 1 MiB o más comparando su contenido entero, y solo cuando lo pides. Tú eliges qué copias mover a la Papelera. Siempre queda al menos una, y se vuelve a leer justo antes de mover las otras.

## Explicaciones y chat con IA

Son opcionales y solo funcionan desde la ventana. Eliges el proveedor: Claude, DeepSeek, OpenAI, OpenRouter, Ollama, LM Studio u otro compatible con OpenAI. Con Ollama o LM Studio en tu equipo, el programa no envía los datos fuera.

- **Tú decides cuándo.** Antes de enviar algo para un análisis ves cuántas carpetas son, a qué servidor van y un costo aproximado, si conocemos el precio del modelo.
- **Qué envía el análisis:** rutas reales, nombres, tamaños y fechas de carpetas de 100 MiB o más que ninguna regla conoce.
- **Qué puede enviar el chat:** los mismos datos, pero de cualquier parte de la unidad escaneada, y las carpetas que cambiaron desde escaneos anteriores. Por eso pide un consentimiento propio, salvo con un modelo local. La conversación no se guarda.
- **Las rutas pueden incluir tu nombre de usuario.** Nunca se envía el contenido de los archivos.
- **La IA solo explica y propone.** Nunca marca algo como seguro ni borra nada. Tú marcas lo que quieras limpiar, y pasa por las mismas comprobaciones de siempre.
- **No pagas dos veces** por analizar una carpeta que no ha cambiado: la respuesta se guarda en tu equipo.
- **Tu clave** queda en el Administrador de credenciales de Windows.

Probado con DeepSeek. Con los demás proveedores, solo con servidores simulados.

## Estado

- [x] Escáner: modo rápido (lee la tabla de archivos de NTFS) y modo normal
- [x] Reglas propias y rutas protegidas, más una parte de Winapp2
- [x] Limpieza con Papelera, comandos oficiales y registro
- [x] Ventana con árbol, mapa del disco y recomendaciones, en español e inglés
- [x] Explicaciones con IA para lo desconocido, con el proveedor que elijas
- [x] Historial, chat y archivos duplicados
- [x] Instalador, sin el certificado de Windows
- [x] Actualizaciones firmadas

## Licencia

Código bajo [GPL-3.0](LICENSE). Las reglas de `rules/winapp2` son del proyecto [Winapp2](https://github.com/MoscaDotTo/Winapp2), con licencia CC BY-SA 4.0. Detalles en [ATTRIBUTION.md](rules/winapp2/ATTRIBUTION.md). El instalador incluye las licencias de las bibliotecas que usa, en `THIRD-PARTY-NOTICES.txt`.
