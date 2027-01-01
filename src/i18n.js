// Traduccion de la interfaz: espanol (idioma original) e ingles.
// Las claves son los textos en espanol; los marcadores usan {nombre}.
(function () {
  const LANG_KEY = "unrustaller.lang";

  function detectLang() {
    try {
      const saved = localStorage.getItem(LANG_KEY);
      if (saved === "es" || saved === "en") return saved;
    } catch (e) {
      /* sin almacenamiento */
    }
    const nav = String(navigator.language || "es").toLowerCase();
    return nav.startsWith("es") ? "es" : "en";
  }

  const lang = detectLang();

  const EN = {
    // ---------- comunes ----------
    "Cerrar": "Close",
    "Cancelar": "Cancel",
    "Desinstalar": "Uninstall",
    "Cola": "Queue",
    "Actualizar": "Update",
    "Automático": "Automatic",
    "Listo": "Done",
    "Restablecer": "Reset",
    "Ocultar": "Hide",
    "Sin datos": "No data",
    "Editor desconocido": "Unknown publisher",
    "Todos los usuarios": "All users",
    "Solo este usuario": "This user only",
    "Windows Installer": "Windows Installer",
    "Programa propio": "Custom program",
    "No disponible": "Not available",
    "No declarada": "Not declared",

    // ---------- barra de titulo y estaticos ----------
    "Versión de la app": "App version",
    "Hay una versión nueva publicada en GitHub": "A new version is published on GitHub",
    "Minimizar": "Minimize",
    "Maximizar": "Maximize",
    "Buscar por nombre, editor o versión": "Search by name, publisher or version",
    "Buscar aplicaciones": "Search applications",
    "Filtrar por tipo": "Filter by type",
    "Todas": "All",
    "Volver a leer el registro": "Read the registry again",
    "Uso de disco por aplicación": "Disk usage by app",
    "Historial de desinstalaciones": "Uninstall history",
    "Cola de desinstalación": "Uninstall queue",
    "Apariencia": "Appearance",
    "Filtrar por editor": "Filter by publisher",
    "Todos los editores": "All publishers",
    "Filtrar por fecha de instalación": "Filter by install date",
    "Cualquier fecha": "Any date",
    "Últimos 30 días": "Last 30 days",
    "Últimos 6 meses": "Last 6 months",
    "Último año": "Last year",
    "Más de un año": "More than a year",
    "Sin fecha": "No date",
    "Filtrar por tamaño": "Filter by size",
    "Cualquier tamaño": "Any size",
    "Menos de 100 MB": "Less than 100 MB",
    "100 MB a 1 GB": "100 MB to 1 GB",
    "Más de 1 GB": "More than 1 GB",
    "Limpiar filtros": "Clear filters",
    "Enviar a cola (0)": "Send to queue (0)",
    "Aplicaciones instaladas": "Installed applications",
    "Seleccionar todas las visibles": "Select all visible",
    "Nombre": "Name",
    "Editor": "Publisher",
    "Versión": "Version",
    "Instalado": "Installed",
    "Último uso": "Last used",
    "Tamaño": "Size",
    "Tipo": "Type",
    "Sin resultados": "No results",
    "Prueba con otro nombre, editor o versión.": "Try another name, publisher or version.",
    "Caché: —": "Cache: —",
    "Registro: —": "Registry: —",
    "Visible en —": "Visible in —",
    "Tamaño: —": "Size: —",
    "Detalles de la aplicación": "Application details",

    // ---------- fechas ----------
    "hoy": "today",
    "ayer": "yesterday",
    "hace {n} días": "{n} days ago",
    "hace {n} meses": "{n} months ago",
    "Hace {n} días": "{n} days ago",
    "Hace {n} meses": "{n} months ago",

    // ---------- lista ----------
    "Seleccionar {name} para la cola": "Select {name} for the queue",
    "{n} de {total} apps": "{n} of {total} apps",
    "Tamaño: {v}": "Size: {v}",
    "Visible en {v}": "Visible in {v}",
    "Caché: {v}": "Cache: {v}",
    "Registro: {v}": "Registry: {v}",
    "Registro: error": "Registry: error",
    "Real: {n} apps": "Measured: {n} apps",
    "Midiendo: {a}/{b}": "Measuring: {a}/{b}",

    // ---------- panel de detalles ----------
    "Elige una aplicación": "Choose an application",
    "Haz clic en una fila o usa las flechas del teclado para ver su versión, editor, tamaño, ubicación y comando de desinstalación.":
      "Click a row or use the arrow keys to see its version, publisher, size, location and uninstall command.",
    "Se puede desinstalar": "Can be uninstalled",
    "Protegida por el sistema": "Protected by the system",
    "Desinstalación silenciosa": "Silent uninstall",
    "No se puede desinstalar": "Cannot be uninstalled",
    "Agregar a la cola de desinstalación": "Add to the uninstall queue",
    "No medible": "Not measurable",
    "Midiendo…": "Measuring…",
    "Tamaño en disco": "Size on disk",
    "Tamaño declarado": "Declared size",
    "Arquitectura": "Architecture",
    "Ámbito": "Scope",
    "Origen": "Source",
    "Ubicación": "Location",
    "Comando de desinstalación": "Uninstall command",
    "Abrir carpeta": "Open folder",
    "Abrir ubicación": "Open file location",
    "No se encontró la carpeta.": "The folder was not found.",
    "No se encontró el desinstalador.": "The uninstaller was not found.",
    "{n} bits": "{n}-bit",

    // ---------- seleccion multiple ----------
    "Enviar a cola ({n})": "Send to queue ({n})",
    "Las aplicaciones marcadas están protegidas por el sistema y no se pueden desinstalar.":
      "The checked applications are protected by the system and cannot be uninstalled.",
    "{n} app(s) enviadas a la cola.": "{n} app(s) sent to the queue.",
    "{n} ya estaban en la cola.": "{n} were already in the queue.",
    "{n} no se pudieron agregar.": "{n} could not be added.",
    "UnRUSTaller no se puede enviar a la cola: desinstálala desde su ficha.":
      "UnRUSTaller cannot be sent to the queue: uninstall it from its own card.",
    "Copiar datos del programa": "Copy app data",
    "Copiar seleccionados": "Copy selected",
    "Nombre: ": "Name: ",
    "Editor: ": "Publisher: ",
    "Versión: ": "Version: ",
    "Instalado: ": "Installed: ",
    "Último uso: ": "Last used: ",
    "Tamaño en disco: ": "Size on disk: ",
    "Tamaño declarado: ": "Declared size: ",
    "Tipo: ": "Type: ",
    "Arquitectura: ": "Architecture: ",
    "Ámbito: ": "Scope: ",
    "Origen: ": "Source: ",
    "Ubicación: ": "Location: ",
    "Comando de desinstalación: ": "Uninstall command: ",

    // ---------- confirmacion de desinstalacion ----------
    "Se ejecutará el desinstalador de la aplicación y se quitará del equipo.":
      "The application uninstaller will run and remove it from the computer.",
    "Se pedirá permiso de administrador. Acepta el aviso de Windows para continuar.":
      "Administrator permission will be requested. Accept the Windows prompt to continue.",
    "Sin ventanas del desinstalador. Recomendado.": "No uninstaller windows. Recommended.",
    "Esta aplicación no declara desinstalación silenciosa. Se abrirá su desinstalador.":
      "This application does not declare a silent uninstall. Its uninstaller will open.",
    "Crear un punto de restauración antes":
      "Create a restore point first",
    "Opcional. Requiere administrador. Windows limita a un punto cada 24 horas.":
      "Optional. Requires administrator. Windows limits to one point every 24 hours.",
    "Es la propia aplicación": "This is the app itself",
    "UnRUSTaller no puede quitarse mientras sigue abierta: su ejecutable está en uso.":
      "UnRUSTaller cannot remove itself while it is open: its executable is in use.",
    "Al confirmar, la ventana se cerrará y se abrirá el desinstalador oficial de UnRUSTaller. Completa la desinstalación en esa ventana.":
      "After you confirm, the window closes and the official UnRUSTaller uninstaller opens. Finish the uninstall in that window.",
    "Se pedirá permiso de administrador.": "Administrator permission will be requested.",
    "Desinstalar y cerrar": "Uninstall and close",
    "Cerrando UnRUSTaller": "Closing UnRUSTaller",
    "La ventana se cierra y se abre el desinstalador. Termina la desinstalación en esa ventana.":
      "The window closes and the uninstaller opens. Finish the uninstall in that window.",
    "No se pudo iniciar": "Could not start",
    "No se puede desinstalar": "Cannot uninstall",
    "No se pudo abrir la carpeta": "Could not open the folder",
    "Desinstalando": "Uninstalling",

    // ---------- progreso ----------
    "Silenciosa": "Silent",
    "Con interfaz": "With interface",
    "Permisos de administrador": "Administrator rights",
    "Punto de restauración": "Restore point",
    "Punto de restauración falló": "Restore point failed",
    "se desinstaló": "was uninstalled",
    "Desinstalación cancelada": "Uninstall cancelled",
    "Desinstalación incompleta": "Uninstall incomplete",
    "No se pudo desinstalar {name}": "Could not uninstall {name}",
    "Desinstalación completada.": "Uninstall completed.",
    "Restos encontrados: {n}": "Leftovers found: {n}",
    "Mover a la papelera": "Move to Recycle Bin",
    "No se encontraron los archivos de esta aplicación en el disco. Se procederá a borrar su clave del registro para que deje de aparecer en la lista. ¿Quieres continuar?":
      "This application's files were not found on disk. Its registry key will be deleted so it stops appearing in the list. Do you want to continue?",
    "Borrar clave del registro": "Delete registry key",
    "Se movieron a la papelera: {n} ({size}).": "Moved to the Recycle Bin: {n} ({size}).",
    "No se pudo mover nada a la papelera.": "Nothing could be moved to the Recycle Bin.",
    "No se pudo limpiar {n} elemento(s).": "Could not clean {n} item(s).",
    "No se pudieron limpiar los restos.": "Could not clean the leftovers.",

    // ---------- cola ----------
    "Completada": "Completed",
    "Cancelada": "Cancelled",
    "Incompleta": "Incomplete",
    "Fallida": "Failed",
    "En curso": "Running",
    "Pendiente": "Pending",
    "{name} ya estaba en la cola.": "{name} was already in the queue.",
    "UnRUSTaller no se puede agregar a la cola: desinstálala desde su ficha, con el botón Desinstalar.":
      "UnRUSTaller cannot be added to the queue: uninstall it from its card with the Uninstall button.",
    "Quitar de la cola": "Remove from queue",
    "En cola": "Queued",
    "Ya está en la cola de desinstalación": "Already in the uninstall queue",
    "Marcar por defecto «Crear un punto de restauración antes de cada app»":
      "Check \"Create a restore point before each app\" by default",
    "Se aplica al agregar aplicaciones a la cola.": "Applies when you add applications to the queue.",
    "Mantener la cola al cerrar la app": "Keep the queue when the app closes",
    "Las aplicaciones pendientes se recuperan al abrirla de nuevo.":
      "Pending applications are restored when you open it again.",
    "Restos: {n}": "Leftovers: {n}",
    "En curso…": "Running…",
    "La cola está vacía. Marca aplicaciones con la casilla y pulsa «Enviar a cola», o usa el botón «Cola» en el panel de detalles.":
      "The queue is empty. Check applications with the checkbox and press \"Send to queue\", or use the \"Queue\" button in the details panel.",
    "{n} app(s) en la cola. Se desinstalan una por una.":
      "{n} app(s) in the queue. They uninstall one by one.",
    "Sin aplicaciones en cola.": "No applications in the queue.",
    "{a} de {b} terminadas.": "{a} of {b} finished.",
    "Quitar terminadas": "Remove finished",
    "Iniciar cola": "Start queue",
    "Crear un punto de restauración antes de cada app": "Create a restore point before each app",
    "Opcional. Requiere administrador.": "Optional. Requires administrator.",
    "Cancelando…": "Cancelling…",
    "Cancelando la desinstalación en curso…": "Cancelling the running uninstall…",
    "Preparando…": "Preparing…",
    "Iniciando el desinstalador…": "Starting the uninstaller…",
    "Cola detenida. Las aplicaciones pendientes siguen en la cola.":
      "Queue stopped. Pending applications stay in the queue.",
    "{name}: se movieron a la papelera {n} elemento(s) ({size}).":
      "{name}: moved {n} item(s) to the Recycle Bin ({size}).",
    "{name}: no se pudo mover nada a la papelera.": "{name}: nothing could be moved to the Recycle Bin.",
    "{name}: no se pudieron limpiar los restos.": "{name}: could not clean the leftovers.",

    // ---------- historial ----------
    "código {n}": "code {n}",
    "Administrador": "Administrator",
    "restos: {v}": "leftovers: {v}",
    "Todavía no desinstalaste nada desde la app.": "You have not uninstalled anything from the app yet.",
    "{n} registro(s), del más reciente al más viejo.": "{n} record(s), newest first.",
    "Sin registros.": "No records.",
    "Vaciar historial": "Clear history",

    // ---------- uso de disco ----------
    "Las {n} apps más grandes de {total}.": "The {n} largest apps out of {total}.",
    "en {n} apps con tamaño conocido": "across {n} applications with known size",
    "Todavía no hay tamaños disponibles.": "No sizes are available yet.",
    "Las barras claras usan el tamaño real medido en disco. Las tenues, con «~», usan el tamaño declarado por la app. Medidos: {a} de {b}.":
      "Bright bars use the real size measured on disk. Dim bars, marked with \"~\", use the size declared by the app. Measured: {a} of {b}.",
    "Haz clic en una app para ver sus datos, desinstalarla, enviarla a la cola o abrir su carpeta.":
      "Click an app to see its data, uninstall it, send it to the queue or open its folder.",
    "Selecciona una app de la lista.": "Select an application from the list.",

    // ---------- apariencia ----------
    "Claro": "Light",
    "Oscuro": "Dark",
    "Sistema": "System",
    "Acrílico": "Acrylic",
    "Desenfoque intenso, poco tinte": "Strong blur, light tint",
    "Mica": "Mica",
    "Fondo del escritorio": "Desktop backdrop",
    "Difuso": "Blur",
    "Desenfoque suave, más velado": "Soft blur, more veiled",
    "Sólido": "Solid",
    "Sin transparencia": "No transparency",
    "Tema, fondo, acento e intensidades. Se aplica al instante y se guarda.":
      "Theme, background, accent and intensity. Applied at once and saved.",
    "Tema": "Theme",
    "Estilo de fondo": "Background style",
    "Color de acento": "Accent color",
    "Acento {c}": "Accent {c}",
    "Color de acento personalizado": "Custom accent color",
    "Color de fondo": "Background color",
    "Fondo {c}": "Background {c}",
    "Color de fondo personalizado": "Custom background color",
    "Intensidad del fondo": "Background intensity",
    "Opacidad de los paneles": "Panel opacity",
    "Vista previa: así se ven las tarjetas y los textos con este estilo.":
      "Preview: this is how cards and text look with this style.",
    "Actualizaciones": "Updates",
    "Busca si hay una versión nueva publicada en GitHub.": "Check if a new version is published on GitHub.",
    "Buscar actualización": "Check for update",
    "Idioma": "Language",
    "Se recarga la interfaz al cambiar el idioma.": "The interface reloads when the language changes.",

    // ---------- actualizaciones ----------
    "Buscando actualización": "Checking for update",
    "Consultando la última versión publicada en GitHub…": "Checking the latest version published on GitHub…",
    "Actualizar a v{v}": "Update to v{v}",
    "Descargar e instalar la versión v{v}": "Download and install version v{v}",
    "Sin actualizaciones": "No updates",
    "Ya tienes la última versión (v{v}).": "You already have the latest version (v{v}).",
    "No se pudo comprobar": "Could not check",
    "Actualización disponible": "Update available",
    "Tienes v{cur} y la última publicada es v{last}.": "You have v{cur} and the latest published version is v{last}.",
    "La versión nueva todavía no tiene instalador publicado.":
      "The new version does not have a published installer yet.",
    "Ver en GitHub": "View on GitHub",
    "Más tarde": "Later",
    "Descargar e instalar": "Download and install",
    "Descargando…": "Downloading…",
    "Descargando la actualización… Al terminar, la app se cerrará y se instalará la versión nueva.":
      "Downloading the update… When it finishes, the app closes and the new version installs.",
    "No se pudo actualizar": "Could not update",
    "No se pudo actualizar: {err}": "Could not update: {err}",
  };

  // Mensajes que llegan del backend en espanol. Se traducen al mostrarlos.
  const BACKEND_EN = {
    "Cancelando…": "Cancelling…",
    "Desinstalación completada.": "Uninstall completed.",
    "Quitando la entrada del registro…": "Removing the registry entry…",
    "Los archivos de la aplicación ya no estaban. Se quitó su registro para que no aparezca en la lista.":
      "The application's files were already gone. Its registry entry was removed so it no longer appears in the list.",
    "No se pudo quitar la entrada del registro.": "Could not remove the registry entry.",
    "No se pudo abrir la clave de desinstalación del registro.":
      "Could not open the registry uninstall key.",
    "No se pudo leer la clave del registro de la aplicación.":
      "Could not read the application's registry key.",
    "Desinstalación completada. Reinicia el equipo para terminar.":
      "Uninstall completed. Restart the computer to finish.",
    "Desinstalación completada. El equipo se reiniciará.": "Uninstall completed. The computer will restart.",
    "Cancelada por el usuario.": "Cancelled by the user.",
    "El desinstalador informó un error fatal (1603).": "The uninstaller reported a fatal error (1603).",
    "Cancelada: no se concedió el permiso de administrador.":
      "Cancelled: administrator permission was not granted.",
    "Cancelada la creación del punto de restauración.": "Restore point creation cancelled.",
    "Esperando permiso de administrador (UAC)…": "Waiting for administrator permission (UAC)…",
    "Desinstalando en silencio…": "Uninstalling silently…",
    "Iniciando el desinstalador…": "Starting the uninstaller…",
    "Creando punto de restauración…": "Creating restore point…",
    "Punto de restauración creado.": "Restore point created.",
    "Esperando a que termine el desinstalador…": "Waiting for the uninstaller to finish…",
    "Esperando a que el iniciador termine la desinstalación…":
      "Waiting for the launcher to finish the uninstall…",
    "Se cerraron procesos de la aplicación antes de desinstalar.":
      "App processes were closed before uninstalling.",
    "Preparando…": "Preparing…",
    "La desinstalación tardó demasiado y se canceló.": "The uninstall took too long and was cancelled.",
    "No se pudo leer el resultado del desinstalador.": "Could not read the uninstaller result.",
    "No se pudo iniciar el desinstalador.": "Could not start the uninstaller.",
    "La aplicación ya no está en la lista.": "The application is no longer in the list.",
    "Esta aplicación no es UnRUSTaller.": "This application is not UnRUSTaller.",
    "Trabajo de desinstalación desconocido.": "Unknown uninstall job.",
    "No se pudo interpretar el comando de desinstalación.": "Could not parse the uninstall command.",
    "Esta aplicación está protegida por el sistema y no se puede desinstalar.":
      "This application is protected by the system and cannot be uninstalled.",
    "No se encontró el código del producto MSI.": "The MSI product code was not found.",
    "La aplicación no tiene comando de desinstalación.": "The application has no uninstall command.",
    "Esta aplicación no declara una desinstalación silenciosa.":
      "This application does not declare a silent uninstall.",
    "UnRUSTaller no puede desinstalarse mientras sigue abierta. Usa el botón Desinstalar de su ficha.":
      "UnRUSTaller cannot uninstall itself while it is open. Use the Uninstall button on its card.",
    "No se pudo crear el punto de restauración. Puede que la protección del sistema esté desactivada, que ya se haya creado uno hoy o que falten permisos de administrador.":
      "Could not create the restore point. System protection may be off, a point may already exist for today, or administrator rights may be missing.",
    "No se pudo consultar GitHub: ": "Could not reach GitHub: ",
    "No se pudo iniciar la instalación.": "Could not start the installation.",
    "No se pudo abrir el navegador.": "Could not open the browser.",
    "La última versión no tiene instalador publicado.": "The latest version has no published installer.",
    "No se pudo preparar la descarga: ": "Could not prepare the download: ",
    "No se pudo descargar la actualización: ": "Could not download the update: ",
    "No se pudo guardar la descarga: ": "Could not save the download: ",
    "La descarga se interrumpió: ": "The download was interrupted: ",
    "No se encontró la ventana principal.": "The main window was not found.",
    "No se encontró el desinstalador.": "The uninstaller was not found.",
    "No se pudo abrir la carpeta: ": "Could not open the folder: ",
    "No se pudo iniciar el desinstalador: ": "Could not start the uninstaller: ",
    "No se pudo esperar al desinstalador: ": "Could not wait for the uninstaller: ",
    "Windows no pudo iniciar el proceso elevado (error ": "Windows could not start the elevated process (error ",
    "No se pudo localizar el ejecutable: ": "Could not locate the executable: ",
    "carpeta": "folder",
    "archivo": "file",
    "acceso directo": "shortcut",
  };

  function format(str, vars) {
    if (!vars) return str;
    return str.replace(/\{(\w+)\}/g, (m, k) => (k in vars ? String(vars[k]) : m));
  }

  /** Traduce un texto de la interfaz (clave en espanol). */
  function t(key, vars) {
    const base = lang === "en" ? EN[key] || key : key;
    return format(base, vars);
  }

  /** Traduce un mensaje que viene del backend en espanol. */
  function tr(msg) {
    const s = String(msg == null ? "" : msg);
    if (lang !== "en") return s;
    if (BACKEND_EN[s]) return BACKEND_EN[s];
    // Mensajes con partes variables.
    let m = s.match(/^El desinstalador terminó con código (\d+)\.$/);
    if (m) return `The uninstaller finished with code ${m[1]}.`;
    m = s.match(/^El desinstalador terminó, pero (.+) sigue instalada\. Cierra la aplicación o su ventana de error y vuelve a intentarlo\.$/);
    if (m) return `The uninstaller finished, but ${m[1]} is still installed. Close the app or its error window and try again.`;
    m = s.match(/^El desinstalador terminó, pero (.+) sigue instalada\. Si cancelaste su ventana, no se hizo ningún cambio\.$/);
    if (m) return `The uninstaller finished, but ${m[1]} is still installed. If you closed its window, no changes were made.`;
    for (const [es, en] of Object.entries(BACKEND_EN)) {
      if (es.endsWith(": ") && s.startsWith(es)) return en + s.slice(es.length);
    }
    return s;
  }

  /** Aplica las traducciones a los elementos estaticos con data-i18n*. */
  function applyStatic() {
    document.documentElement.lang = lang;
    for (const el of document.querySelectorAll("[data-i18n]")) {
      el.textContent = t(el.dataset.i18n);
    }
    for (const el of document.querySelectorAll("[data-i18n-ph]")) {
      el.setAttribute("placeholder", t(el.dataset.i18nPh));
    }
    for (const el of document.querySelectorAll("[data-i18n-title]")) {
      el.setAttribute("title", t(el.dataset.i18nTitle));
    }
    for (const el of document.querySelectorAll("[data-i18n-aria]")) {
      el.setAttribute("aria-label", t(el.dataset.i18nAria));
    }
    if (document.title) document.title = "UnRUSTaller";
  }

  function setLang(next) {
    try {
      localStorage.setItem(LANG_KEY, next);
    } catch (e) {
      /* sin almacenamiento */
    }
    location.reload();
  }

  window.__I18N__ = { lang, t, tr, applyStatic, setLang };
  window.t = t;
  window.tr = tr;
})();
