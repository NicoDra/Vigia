# Vigía

Consultá cuánto te queda de tus suscripciones de IA y cuándo se renueva cada cuota desde la bandeja de Windows 11. Hecho en Rust y Win32.

[**Descargar Vigia.exe para Windows x64**](https://github.com/NicoDra/Vigia/releases/latest/download/Vigia.exe) · [Versiones y checksums](https://github.com/NicoDra/Vigia/releases)

![Panel claro y ajustes oscuros de Vigía con datos de ejemplo](brand/vigia/Interfaz.png)

## Primeros pasos

**Instalador:** ejecutá `Vigia-Setup-1.1.0.exe`. Instala Vigía para tu usuario y crea un acceso en Inicio. Podés elegir el acceso al escritorio, el inicio con Windows y las descargas verificadas de Codex y Antigravity. Si las elegís, omití la descarga manual de esas herramientas. Para actualizar, salí de Vigía y ejecutá el nuevo instalador. Desinstalá desde Aplicaciones instaladas de Windows. Las preferencias y sesiones se conservan.

**Versión portable:**

1. Creá una carpeta para Vigía y guardá `Vigia.exe` ahí. No requiere instalar Rust.
2. Agregá los componentes de los proveedores que uses, según la tabla.
3. Ejecutá `Vigia.exe` y abrí **Ajustes**. Conectá tus cuentas o activá **Modo de demostración** para probar con datos ficticios.

| Proveedor | Cómo conectarlo |
| --- | --- |
| OpenAI / ChatGPT | Descargá [Codex CLI para Windows x64](https://github.com/openai/codex/releases/download/rust-v0.180.0/codex-x86_64-pc-windows-msvc.exe), renombralo `codex.exe` y dejalo junto a `Vigia.exe`. Elegí **Conectar** y autorizá en el navegador. Admite varias cuentas. |
| Google Antigravity | Instalá [Antigravity CLI](https://antigravity.google/docs/cli/getting-started/) en su ubicación predeterminada o dejá `agy.exe` junto a `Vigia.exe`. Vigía usa la sesión activa de Google. Desvincularla del widget no cierra la sesión de la CLI. |
| Kimi AI | Creá una clave internacional en [Kimi Code](https://www.kimi.ai/code/console). En **Configurar → Ingresar clave**, dejá `Kimi` como usuario y pegá la clave `sk-kimi-…` en **Contraseña**. No uses tu contraseña personal. |
| Claude Free | Acceso manual al panel oficial. No hay lectura automática de cuotas para este plan. |

Las herramientas de OpenAI y Google se descargan por separado. Se probaron Codex CLI 0.180.0 y Antigravity CLI 1.6.4. El formato y la disponibilidad de las cuotas dependen de cada proveedor.

## Uso y privacidad

- Clic en el búho para ver las cuotas. Clic derecho para actualizar, abrir Ajustes o salir. `Esc` vuelve u oculta el panel.
- Actualización cada cinco minutos y bajo demanda. El panel muestra porcentajes **restantes** y los tiempos de reinicio informados.
- Cuando Windows informa **Sin conexión a internet**, Vigía atenúa las cuotas guardadas y vuelve a consultarlas al recuperar conexión.
- **Ajustes → Iniciar con Windows** abre Vigía en la bandeja al iniciar sesión. Si usás la versión portable, desactivá esta opción antes de mover o borrar el ejecutable.
- En **Ajustes → Administrar** podés editar el alias de cada cuenta. **Ocultar correos** cambia los nombres visibles, no los datos guardados.
- Preferencias, correos y último resumen en `%LOCALAPPDATA%\AiUsageTray`. Codex usa perfiles separados y el almacén de credenciales de Windows. La clave de Kimi se guarda en el Administrador de credenciales. Google gestiona su propia sesión.
- Para actualizar la versión portable, elegí **Salir de Vigía** y reemplazá el ejecutable. Para quitar cuentas, desconectalas antes de borrar el programa.

## Compilar

Windows x64, Rust estable con MSVC, Visual Studio Build Tools con C++ y Windows SDK.

```powershell
cargo build --release --locked
# Opcional: generar instalador con Inno Setup 6.7.3
ISCC.exe Vigia.iss
cargo test --locked
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
```

El ejecutable se genera en `target\release\vigia.exe`. Los recursos gráficos ya están incluidos. Las pruebas opcionales de renderizado y Codex se ejecutan con `cargo test --locked -- --include-ignored` con `codex.exe` junto al binario de depuración.

## Identidad e iconos

[Manual de marca](brand/vigia/Manual-Vigia.pdf). Iconos de proveedores de [LobeHub](assets/ui/LobeHub-LICENSE) y controles de [Lucide](assets/ui/Lucide-LICENSE). Las marcas pertenecen a sus respectivos titulares. Vigía es un proyecto independiente.
