import { createContext, useContext } from "react";
import type { ApiError, Reason } from "./api";

export type Lang = "es" | "en";

const es = {
  scanAgain: "Escanear otra vez", cancel: "Cancelar", fast: "Rápido", normal: "Normal", mode: "Modo de escaneo", drive: "Unidad",
  theme: "Cambiar tema", language: "Idioma",
  safe: "Seguro", review: "Revisar", keep: "No tocar", none: "Sin clasificar", unseen: "Sin leer", free: "Libre", cut: "Marcado",
  folders: "Carpetas", hideFolders: "Ocultar carpetas", showFolders: "Mostrar carpetas",
  hideRecs: "Ocultar panel derecho", showRecs: "Mostrar panel derecho", loading: "Cargando",
  color: "Color", byVerdict: "Veredicto", byKind: "Tipo",
  programs: "Programas", media: "Fotos y vídeo", code: "Código y paquetes", other: "Otros",
  up: "Subir un nivel", small: "Elementos pequeños",
  noRule: "Ninguna regla lo reconoce. Míralo tú antes de decidir.",
  inside: "Contiene elementos con veredicto.",
  unreadable: "Windows no dejó leer esta carpeta. Su tamaño puede ser mayor.",
  explorer: "Mostrar en el Explorador", ifDeleted: "Si lo borras", comeBack: "Para recuperarlo",
  recs: "Limpiar", markSafe: "Marcar todo lo seguro", unmark: "Quitar marcas",
  safeHint: "Se vuelve a crear o descargar.", reviewHint: "Márcalos uno a uno.", keepHint: "No se pueden marcar.",
  external: "Regla de la lista Winapp2, sin comprobar por nosotros.",
  noRecs: "Ninguna regla reconoció nada en esta unidad.",
  hide: "Ocultar elementos", synced: "Está sincronizado: también se borrará de la nube.",
  cloud: "Solo está en la nube. Aquí no ocupa espacio.",
  useCommand: "Limpiar con el comando oficial", reviewClean: "Revisar y limpiar", nothing: "Marca algo para limpiar",
  binNote: "El espacio se libera al vaciar la Papelera.",
  confirmTitle: "Confirma qué se va a limpiar", emptyPlan: "Nada de lo marcado se puede limpiar ahora.",
  onlyCommands: "Se ejecutarán comandos oficiales.",
  toBin: "A la Papelera", commands: "Comandos oficiales",
  commandWarning: "Esto no pasa por la Papelera y no se puede deshacer.",
  moveToBin: "Mover a la Papelera", runCommand: "Ejecutar comando", moveAndRun: "Mover y ejecutar", back: "Volver",
  cleaning: "Limpiando", stop: "Detener", stopping: "Deteniendo. Termina el elemento actual.",
  nothingMoved: "No se movió nada a la Papelera", commandsDone: "Comandos terminados",
  binResult: "El espacio se libera al vaciar la Papelera. La aplicación no la vacía por ti.",
  moved: "Movidos", skipped: "No se tocaron", failed: "Con problemas", openBin: "Abrir la Papelera", close: "Cerrar",
  partial: "Se movió solo una parte. Revisa la carpeta y la Papelera.",
  notInBin: "Ya no está en su sitio y Windows no confirmó que esté en la Papelera.",
  startTitle: "Elige una unidad y mira qué ocupa espacio",
  startText: "El escaneo solo lee. Nada se borra sin que lo marques y lo confirmes.",
  startFast: "Escaneo rápido", startNormal: "Escaneo normal",
  startHint: "El rápido pide permiso de administrador y ve todo el disco. El normal no lo pide, pero omite carpetas sin acceso.",
  onlyNtfs: "El escaneo rápido solo funciona en unidades NTFS.",
  classifying: "Si tarda al final, está aplicando las reglas.",
  changed: "Limpiaste elementos después del escaneo. Escanea otra vez para ver los tamaños exactos.",
  dismiss: "Cerrar aviso",
  scanning: (d: string) => `Escaneando ${d}`,
  read: (f: string, b: string) => `${f} archivos, ${b} leídos`,
  files: (n: string) => (n === "1" ? "1 archivo" : `${n} archivos`),
  see: (n: number) => (n === 1 ? "Ver el elemento" : `Ver ${n} elementos`),
  more: (n: number) => `Ver ${n} más`,
  idle: (d: number) => (d === 1 ? "Proyecto sin cambios desde hace 1 día" : `Proyecto sin cambios desde hace ${d} días`),
  clean: (s: string) => `Revisar y limpiar ${s}`,
  confirmText: (n: number, s: string) =>
    n === 1 ? `1 elemento, ${s}, irá a la Papelera. Puedes restaurarlo desde ahí.` : `${n} elementos, ${s}, irán a la Papelera. Puedes restaurarlos desde ahí.`,
  inBin: (s: string) => `${s} en la Papelera`,
  progress: (a: number, b: number) => `${a} de ${b}`,
  exit: (c: number | null) => (c === 0 ? "Terminó bien" : c === null ? "Detenido" : `Terminó con error ${c}`),
  freed: (s: string) => `${s} más de espacio libre`,
  noAccess: (n: number) => (n === 1 ? "1 carpeta sin acceso" : `${n} carpetas sin acceso`),
  view: "Vista", changes: "Cambios", since: "Desde el escaneo del", inTotal: "En total:",
  changeKinds: { grown: "Crecieron", new: "Nuevas, o con menos de 50 MiB antes", shrunk: "Se redujeron", gone: "Ya no están" },
  otherMode: "Un escaneo fue rápido y el otro normal. El normal omite carpetas sin permiso, así que parte de la diferencia puede no ser real.",
  noPast: "No hay un escaneo anterior de esta unidad para comparar. Los cambios aparecerán cuando la escanees otra vez.",
  noChanges: "Ninguna carpeta cambió 10 MiB o más.", notSaved: "Este escaneo no se guardó en el historial.",
  clearHistory: "Borrar historial", clearAsk: "Se olvidarán los escaneos guardados de todas las unidades. Tus archivos no se tocan.",
  historyNote: "Se guardan en este equipo los últimos 20 escaneos por unidad, solo con carpetas de 50 MiB o más.",
  nowTakes: (s: string) => `Ahora ocupa ${s}`,
  fromTo: (a: string, b: string) => `De ${a} a ${b}`,
  moreChanges: (n: number) => (n === 1 ? "Hay 1 cambio más pequeño." : `Hay ${n} cambios más pequeños.`),
  duplicates: "Duplicados", copySearch: "Buscar duplicados", copyAgain: "Buscar otra vez",
  copyAbout: "Compara el contenido de los archivos de 1 MiB o más. Omite lo que ya reconoce una regla, las rutas protegidas y lo que solo está en la nube. Puede tardar varios minutos.",
  copyHint: "Marca las copias que sobran, una a una. Siempre queda al menos una.",
  noCopies: "No se encontraron archivos duplicados.", copyLast: "Se queda: es la única sin marcar.",
  copyChoosing: "Buscando archivos que se parecen", copyReading: "Comparando archivos enteros", copyStays: "Se queda esta copia idéntica:",
  copyTotal: (n: number, s: string) => (n === 1 ? `1 grupo de copias. Se pueden liberar ${s}.` : `${n} grupos de copias. Se pueden liberar ${s}.`),
  copyUnread: (n: number) => (n === 1 ? "1 archivo no se pudo comparar: está en uso, sin permiso o cambió." : `${n} archivos no se pudieron comparar: están en uso, sin permiso o cambiaron.`),
  copies: (n: number) => `${n} copias idénticas`, copyFrees: (s: string) => `Libera ${s} si dejas una.`,
  copyMore: (n: number) => (n === 1 ? "Hay 1 copia más." : `Hay ${n} copias más.`),
  modified: (d: string) => `Modificado: ${d}`, progressOf: (a: string, b: string) => `${a} de ${b}`,
  ai: "IA", aiSection: "Explicado por IA", aiSectionHint: "Puede equivocarse. Compruébalo tú.",
  aiExplain: "Explicar carpetas sin clasificar", aiAgain: "Explicar más",
  aiTitle: "Explicar carpetas con IA", aiSetup: "Elige el proveedor de IA", aiRunning: "Preguntando a la IA",
  aiProvider: "Proveedor", aiUrl: "Dirección del servidor", aiModel: "Modelo", aiKey: "Clave de API", aiKeyOptional: "Clave de API (opcional)",
  updates: "Actualizaciones", updateSee: "Ver", updateLook: "Buscar actualizaciones", updateLooking: "Buscando", updateInstall: "Actualizar y reiniciar",
  updateNow: (v: string) => `Tienes la versión ${v}.`, updateFound: (v: string) => `Hay una versión nueva: ${v}`, updateNone: "Ya tienes la última versión.",
  updateHow: "Se descarga, se comprueba su firma y el programa se vuelve a abrir. Tus ajustes y el historial se conservan. El escaneo abierto se pierde.",
  updateAuto: "Buscar al abrir el programa", updateSends: "Solo se conecta con GitHub, y no envía nada de tus discos.",
  updateStarting: "Descargando", updateGetting: (a: string, b: string) => `Descargando: ${a} de ${b}`,
  aiPick: "Elige un modelo", aiLoading: "Cargando modelos", aiNeedKey: "Escribe la clave para ver los modelos", aiNeedUrl: "Escribe la dirección para ver los modelos", aiRetry: "Reintentar",
  aiGone: (m: string) => `El proveedor ya no ofrece ${m}. Elige otro modelo.`,
  aiKeySaved: "Guardada", aiKeyPlace: "Se guarda en el Administrador de credenciales de Windows.", aiForget: "Borrar la clave guardada",
  aiRetention: "Con Claude Opus 5.6, Anthropic conserva los datos 30 días.",
  aiAgree: "Acepto enviar estos datos a ese servidor", aiSave: "Guardar y ver el costo", aiChange: "Cambiar",
  aiNothing: "No hay carpetas grandes sin clasificar.", aiStart: "Analizar",
  aiLocalCost: "Sin costo: el modelo corre en este equipo.", aiNoPrice: "No conocemos el precio de este modelo.",
  aiRough: "Es una estimación. El proveedor cobra lo que use de verdad.", aiNoSend: "Ya están todas respondidas. No se envía nada.",
  aiStays: "Los datos no salen de este equipo.", aiStopped: "Análisis detenido", aiStopping: "Deteniendo",
  aiStoppedCost: "El proveedor puede cobrar también la petición que se detuvo.",
  aiMayFail: "Son explicaciones, no permisos para borrar. La IA puede equivocarse.",
  aiProgram: "Programa", aiConfidence: { low: "confianza baja", medium: "confianza media", high: "confianza alta" },
  aiNames: { claude: "Claude", deepseek: "DeepSeek", openai: "OpenAI", openrouter: "OpenRouter", ollama: "Ollama (en este equipo)", lmstudio: "LM Studio (en este equipo)", custom: "Otro compatible con OpenAI" } as Record<string, string>,
  aiNotice: (s: string) => `Se enviarán a ${s} las rutas reales de tus carpetas grandes sin clasificar, con nombres, tamaños y fechas. Las rutas pueden incluir tu nombre de usuario. Nunca se envía el contenido de los archivos.`,
  aiSends: (s: string) => `Se envían rutas, nombres, tamaños y fechas a ${s}. Nunca el contenido.`,
  aiFolders: (n: number, s: string) => (n === 1 ? `1 carpeta sin clasificar, ${s}` : `${n} carpetas sin clasificar, ${s}`),
  aiFromCache: (n: number) => (n === 1 ? "1 ya estaba respondida y no se paga otra vez." : `${n} ya estaban respondidas y no se pagan otra vez.`),
  aiCost: (s: string) => `Costo aproximado: ${s}.`,
  aiDone: (n: number) => (n === 1 ? "1 carpeta explicada" : `${n} carpetas explicadas`),
  aiUnanswered: (n: number) => (n === 1 ? "1 carpeta quedó sin respuesta válida." : `${n} carpetas quedaron sin respuesta válida.`),
  save: "Guardar", chat: "Chat", chatYou: "Tú", chatQuestion: "Pregunta por este escaneo", chatSend: "Preguntar", chatNew: "Empezar de nuevo",
  chatAbout: "Pregunta qué ocupa espacio o qué se puede limpiar. La IA solo mira el escaneo y propone: no puede marcar ni borrar nada. La conversación no se guarda.",
  chatAgree: "Acepto y quiero chatear", chatWaiting: "La IA está mirando el escaneo",
  chatNoLook: "Respondió sin mirar el escaneo.",
  chatProposal: "Propuesta de la IA", chatProposalHint: "Marca lo que quieras limpiar. Puede equivocarse.",
  chatNotice: (s: string) => `Para responder, la IA puede pedir rutas reales, nombres, tamaños y fechas de cualquier parte de esta unidad, no solo de las carpetas sin clasificar, y las carpetas que cambiaron desde escaneos anteriores. Se enviarán a ${s}. Las rutas pueden incluir tu nombre de usuario. Nunca se envía el contenido de los archivos.`,
  chatSends: (s: string) => `Se envían rutas, nombres, tamaños y fechas a ${s}.`,
  aiUsed: (a: string, b: string) => `Tokens usados: ${a} de entrada y ${b} de salida.`,
};

export type Texts = typeof es;

const en: Texts = {
  scanAgain: "Scan again", cancel: "Cancel", fast: "Fast", normal: "Normal", mode: "Scan mode", drive: "Drive",
  theme: "Change theme", language: "Language",
  safe: "Safe", review: "Review", keep: "Do not touch", none: "Unclassified", unseen: "Not read", free: "Free", cut: "Marked",
  folders: "Folders", hideFolders: "Hide folders", showFolders: "Show folders",
  hideRecs: "Hide right panel", showRecs: "Show right panel", loading: "Loading",
  color: "Color", byVerdict: "Verdict", byKind: "Type",
  programs: "Programs", media: "Photos and video", code: "Code and packages", other: "Other",
  up: "Go up one level", small: "Small items",
  noRule: "No rule recognizes it. Look at it yourself before deciding.",
  inside: "It contains items with a verdict.",
  unreadable: "Windows did not allow reading this folder. It may be larger.",
  explorer: "Show in Explorer", ifDeleted: "If you delete it", comeBack: "To get it back",
  recs: "Clean up", markSafe: "Mark everything safe", unmark: "Clear marks",
  safeHint: "It is created or downloaded again.", reviewHint: "Mark them one by one.", keepHint: "These cannot be marked.",
  external: "Rule from the Winapp2 list, not checked by us.",
  noRecs: "No rule recognized anything on this drive.",
  hide: "Hide items", synced: "It is synced: the cloud copy will be deleted too.",
  cloud: "It is only in the cloud. It takes no space here.",
  useCommand: "Clean with the official command", reviewClean: "Review and clean", nothing: "Mark something to clean",
  binNote: "Space is freed when you empty the Recycle Bin.",
  confirmTitle: "Confirm what will be cleaned", emptyPlan: "Nothing you marked can be cleaned now.",
  onlyCommands: "Official commands will run.",
  toBin: "To the Recycle Bin", commands: "Official commands",
  commandWarning: "This skips the Recycle Bin and cannot be undone.",
  moveToBin: "Move to Recycle Bin", runCommand: "Run command", moveAndRun: "Move and run", back: "Back",
  cleaning: "Cleaning", stop: "Stop", stopping: "Stopping. The current item will finish.",
  nothingMoved: "Nothing was moved to the Recycle Bin", commandsDone: "Commands finished",
  binResult: "Space is freed when you empty the Recycle Bin. The app does not empty it for you.",
  moved: "Moved", skipped: "Left alone", failed: "With problems", openBin: "Open Recycle Bin", close: "Close",
  partial: "Only part of it was moved. Check the folder and the Recycle Bin.",
  notInBin: "It is no longer in its place and Windows did not confirm it is in the Recycle Bin.",
  startTitle: "Pick a drive and see what takes up space",
  startText: "Scanning only reads. Nothing is deleted until you mark it and confirm it.",
  startFast: "Fast scan", startNormal: "Normal scan",
  startHint: "Fast asks for administrator permission and sees the whole drive. Normal does not ask, but skips folders it cannot access.",
  onlyNtfs: "The fast scan only works on NTFS drives.",
  classifying: "If the end takes a while, it is applying the rules.",
  changed: "You cleaned items after the scan. Scan again to see exact sizes.",
  dismiss: "Close notice",
  scanning: (d) => `Scanning ${d}`,
  read: (f, b) => `${f} files, ${b} read`,
  files: (n) => (n === "1" ? "1 file" : `${n} files`),
  see: (n) => (n === 1 ? "Show the item" : `Show ${n} items`),
  more: (n) => `Show ${n} more`,
  idle: (d) => (d === 1 ? "Project unchanged for 1 day" : `Project unchanged for ${d} days`),
  clean: (s) => `Review and clean ${s}`,
  confirmText: (n, s) =>
    n === 1 ? `1 item, ${s}, will go to the Recycle Bin. You can restore it from there.` : `${n} items, ${s}, will go to the Recycle Bin. You can restore them from there.`,
  inBin: (s) => `${s} in the Recycle Bin`,
  progress: (a, b) => `${a} of ${b}`,
  exit: (c) => (c === 0 ? "Finished" : c === null ? "Stopped" : `Finished with error ${c}`),
  freed: (s) => `${s} more free space`,
  noAccess: (n) => (n === 1 ? "1 folder without access" : `${n} folders without access`),
  view: "View", changes: "Changes", since: "Since the scan of", inTotal: "In total:",
  changeKinds: { grown: "Grew", new: "New, or under 50 MiB before", shrunk: "Shrank", gone: "No longer there" },
  otherMode: "One scan was fast and the other normal. Normal skips folders without permission, so part of the difference may not be real.",
  noPast: "There is no earlier scan of this drive to compare with. Changes will appear when you scan it again.",
  noChanges: "No folder changed by 10 MiB or more.", notSaved: "This scan was not saved in the history.",
  clearHistory: "Clear history", clearAsk: "The saved scans of every drive will be forgotten. Your files are not touched.",
  historyNote: "The last 20 scans of each drive are kept on this computer, only with folders of 50 MiB or more.",
  nowTakes: (s) => `Now takes ${s}`,
  fromTo: (a, b) => `From ${a} to ${b}`,
  moreChanges: (n) => (n === 1 ? "There is 1 smaller change." : `There are ${n} smaller changes.`),
  duplicates: "Duplicates", copySearch: "Find duplicates", copyAgain: "Search again",
  copyAbout: "Compares the content of files of 1 MiB or more. Leaves out what a rule already recognizes, protected paths and what is only in the cloud. It can take several minutes.",
  copyHint: "Mark the copies you do not need, one by one. At least one always stays.",
  noCopies: "No duplicate files were found.", copyLast: "It stays: it is the only one not marked.",
  copyChoosing: "Looking for files that look alike", copyReading: "Comparing whole files", copyStays: "This identical copy stays:",
  copyTotal: (n, s) => (n === 1 ? `1 group of copies. ${s} can be freed.` : `${n} groups of copies. ${s} can be freed.`),
  copyUnread: (n) => (n === 1 ? "1 file could not be compared: it is in use, not allowed or it changed." : `${n} files could not be compared: they are in use, not allowed or they changed.`),
  copies: (n) => `${n} identical copies`, copyFrees: (s) => `Frees ${s} if you keep one.`,
  copyMore: (n) => (n === 1 ? "There is 1 more copy." : `There are ${n} more copies.`),
  modified: (d) => `Modified: ${d}`, progressOf: (a, b) => `${a} of ${b}`,
  ai: "AI", aiSection: "Explained by AI", aiSectionHint: "It can be wrong. Check it yourself.",
  aiExplain: "Explain unclassified folders", aiAgain: "Explain more",
  aiTitle: "Explain folders with AI", aiSetup: "Choose the AI provider", aiRunning: "Asking the AI",
  aiProvider: "Provider", aiUrl: "Server address", aiModel: "Model", aiKey: "API key", aiKeyOptional: "API key (optional)",
  updates: "Updates", updateSee: "View", updateLook: "Check for updates", updateLooking: "Checking", updateInstall: "Update and restart",
  updateNow: (v) => `You have version ${v}.`, updateFound: (v) => `There is a new version: ${v}`, updateNone: "You already have the latest version.",
  updateHow: "It is downloaded, its signature is checked and the program opens again. Your settings and history are kept. The open scan is lost.",
  updateAuto: "Check when the program opens", updateSends: "It only connects to GitHub, and sends nothing about your drives.",
  updateStarting: "Downloading", updateGetting: (a, b) => `Downloading: ${a} of ${b}`,
  aiPick: "Choose a model", aiLoading: "Loading models", aiNeedKey: "Enter the key to see the models", aiNeedUrl: "Enter the address to see the models", aiRetry: "Try again",
  aiGone: (m) => `The provider no longer offers ${m}. Choose another model.`,
  aiKeySaved: "Saved", aiKeyPlace: "It is kept in the Windows Credential Manager.", aiForget: "Delete the saved key",
  aiRetention: "With Claude Opus 5.6, Anthropic keeps the data for 30 days.",
  aiAgree: "I agree to send this data to that server", aiSave: "Save and see the cost", aiChange: "Change",
  aiNothing: "There are no large unclassified folders.", aiStart: "Analyze",
  aiLocalCost: "No cost: the model runs on this computer.", aiNoPrice: "We do not know the price of this model.",
  aiRough: "This is an estimate. The provider charges what it really uses.", aiNoSend: "All of them are already answered. Nothing is sent.",
  aiStays: "The data does not leave this computer.", aiStopped: "Analysis stopped", aiStopping: "Stopping",
  aiStoppedCost: "The provider may also charge the request that was stopped.",
  aiMayFail: "These are explanations, not permission to delete. The AI can be wrong.",
  aiProgram: "Program", aiConfidence: { low: "low confidence", medium: "medium confidence", high: "high confidence" },
  aiNames: { claude: "Claude", deepseek: "DeepSeek", openai: "OpenAI", openrouter: "OpenRouter", ollama: "Ollama (on this computer)", lmstudio: "LM Studio (on this computer)", custom: "Other compatible with OpenAI" },
  aiNotice: (s) => `The real paths of your large unclassified folders will be sent to ${s}, with names, sizes and dates. Paths can include your user name. File content is never sent.`,
  aiSends: (s) => `Paths, names, sizes and dates are sent to ${s}. Never the content.`,
  aiFolders: (n, s) => (n === 1 ? `1 unclassified folder, ${s}` : `${n} unclassified folders, ${s}`),
  aiFromCache: (n) => (n === 1 ? "1 was already answered and is not paid again." : `${n} were already answered and are not paid again.`),
  aiCost: (s) => `Approximate cost: ${s}.`,
  aiDone: (n) => (n === 1 ? "1 folder explained" : `${n} folders explained`),
  aiUnanswered: (n) => (n === 1 ? "1 folder got no valid answer." : `${n} folders got no valid answer.`),
  save: "Save", chat: "Chat", chatYou: "You", chatQuestion: "Ask about this scan", chatSend: "Ask", chatNew: "Start again",
  chatAbout: "Ask what takes up space or what can be cleaned. The AI only looks at the scan and proposes: it cannot mark or delete anything. The conversation is not saved.",
  chatAgree: "I agree and want to chat", chatWaiting: "The AI is looking at the scan",
  chatNoLook: "It answered without looking at the scan.",
  chatProposal: "Proposed by the AI", chatProposalHint: "Mark what you want to clean. It can be wrong.",
  chatNotice: (s) => `To answer, the AI can ask for real paths, names, sizes and dates from anywhere on this drive, not only from unclassified folders, and for the folders that changed since earlier scans. They will be sent to ${s}. Paths can include your user name. File content is never sent.`,
  chatSends: (s) => `Paths, names, sizes and dates are sent to ${s}.`,
  aiUsed: (a, b) => `Tokens used: ${a} in and ${b} out.`,
};

export const texts: Record<Lang, Texts> = { es, en };

/** Every reason of the cleaner, by its name in Rust. */
export const reasons: Record<string, [string, string]> = {
  "not-offered": ["No es un elemento que se pueda limpiar.", "This item cannot be cleaned."],
  "needs-acknowledgement": ["Está sincronizado con la nube. Márcalo uno a uno para incluirlo.", "It is synced with the cloud. Mark it by itself to include it."],
  protected: ["Es una ruta protegida.", "It is a protected path."],
  link: ["Es un enlace a otro sitio.", "It is a link to another place."],
  redirected: ["La ruta lleva ahora a otro sitio.", "The path now leads somewhere else."],
  changed: ["Cambió después del escaneo. Escanea otra vez para incluirlo.", "It changed after the scan. Scan again to include it."],
  gone: ["Ya no existe.", "It no longer exists."],
  "cloud-only": ["Solo está en la nube. Borrarlo no libera espacio aquí.", "It is only in the cloud. Deleting it frees nothing here."],
  unreadable: ["No se pudo leer entero.", "It could not be read completely."],
  "parent-busy": ["Otro programa está usando su carpeta.", "Another program is using its folder."],
  "unsafe-name": ["Su nombre puede confundirse con otro archivo.", "Its name could be mistaken for another file."],
  "too-long": ["Su ruta es demasiado larga para la Papelera.", "Its path is too long for the Recycle Bin."],
  "bin-full": ["No cabe en la Papelera. Vacíala o amplía su tamaño.", "It does not fit in the Recycle Bin. Empty it or make it larger."],
  "bin-disabled": ["La Papelera está desactivada en esta unidad.", "The Recycle Bin is turned off on this drive."],
  "no-bin": ["Esta unidad no tiene Papelera.", "This drive has no Recycle Bin."],
  "would-delete-forever": ["Windows lo iba a borrar para siempre.", "Windows was about to delete it forever."],
  "no-copy-left": ["No quedaría otra copia idéntica, o no se pudo comprobar.", "No other identical copy would be left, or it could not be checked."],
  "inside-another": ["Está dentro de una carpeta que también marcaste.", "It is inside a folder that you also marked."],
  cancelled: ["Lo detuviste antes de llegar aquí.", "You stopped before it got here."],
};

export function reasonText(r: Reason, lang: Lang): string {
  const name = typeof r === "string" ? r : (Object.keys(r)[0] ?? "");
  const text = reasons[name]?.[lang === "es" ? 0 : 1] ?? name;
  const detail = typeof r === "string" ? "" : (r[name] ?? "");
  return detail ? `${text} (${detail})` : text;
}

const errors: Record<string, [string, string]> = {
  declined: ["No diste permiso de administrador. Puedes usar el escaneo normal, que no lo pide.", "You declined administrator permission. The normal scan does not need it."],
  busy: ["Ya hay un escaneo, una búsqueda o una limpieza en curso.", "A scan, a search or a cleanup is already running."],
  "not-found": ["Ese elemento ya no está disponible. Escanea otra vez.", "That item is no longer available. Scan again."],
  "stale-scan": ["Esos datos son de un escaneo anterior. Escanea otra vez.", "That belongs to an earlier scan. Scan again."],
  "stale-plan": ["Esa confirmación ya no vale. Revisa la lista otra vez.", "That confirmation is no longer valid. Review the list again."],
  "bad-url": ["La dirección no vale. Usa https, o http solo para este equipo.", "The address is not valid. Use https, or http only for this computer."],
  "no-key": ["Falta la clave de API de ese servidor.", "The API key of that server is missing."],
  "not-accepted": ["Todavía no aceptaste enviar datos a ese servidor.", "You have not agreed to send data to that server yet."],
  "bad-key": ["El proveedor no aceptó la clave.", "The provider did not accept the key."],
  "no-credit": ["Tu cuenta del proveedor no tiene saldo.", "Your provider account has no credit."],
  "model-not-found": ["El proveedor no conoce ese modelo. Elige otro o revisa la dirección.", "The provider does not know that model. Choose another one or check the address."],
  "rate-limit": ["El proveedor está limitando las peticiones. Prueba más tarde.", "The provider is limiting requests. Try later."],
  unreachable: ["No se pudo conectar con el servidor.", "The server could not be reached."],
  timeout: ["El servidor tardó demasiado.", "The server took too long."],
  refused: ["El modelo se negó a responder.", "The model refused to answer."],
  "cut-off": ["La respuesta llegó cortada.", "The answer was cut off."],
  "bad-answer": ["El modelo no dio una respuesta válida.", "The model did not give a valid answer."],
  http: ["El servidor respondió con un error.", "The server answered with an error."],
  "ai-busy": ["La IA ya está con otra petición.", "The AI is already busy with another request."],
  "update-check": ["No se pudo buscar una versión nueva. Prueba más tarde.", "Could not check for a new version. Try later."],
  "update-signature": ["La firma de la actualización no es válida. No se instaló nada.", "The signature of the update is not valid. Nothing was installed."],
  "update-failed": ["No se pudo descargar o abrir la actualización.", "The update could not be downloaded or opened."],
  "no-models": ["El servidor no dio una lista de modelos.", "The server gave no list of models."],
  "no-tools": ["Este modelo no admite herramientas, así que no puede mirar el escaneo. Elige otro modelo para chatear.", "This model does not support tools, so it cannot look at the scan. Choose another model to chat."],
};

export function errorText(e: ApiError, lang: Lang): string {
  const known = errors[e.code]?.[lang === "es" ? 0 : 1];
  if (known && e.code === "http") return `${known} (${e.detail})`;
  return known ?? (lang === "es" ? `Algo falló: ${e.detail ?? e.code}` : `Something failed: ${e.detail ?? e.code}`);
}

export function formatSize(bytes: number, lang: Lang): string {
  const units = ["B", "KiB", "MiB", "GiB", "TiB"];
  let v = Math.abs(bytes);
  let u = 0;
  while (v >= 1024 && u < units.length - 1) {
    v /= 1024;
    u++;
  }
  const digits = u === 0 || v >= 100 ? 0 : 1;
  const n = v.toLocaleString(lang, { minimumFractionDigits: digits, maximumFractionDigits: digits });
  return `${bytes < 0 ? "-" : ""}${n} ${units[u]}`;
}

/** Small amounts keep two useful digits. */
export function formatCost(usd: number, lang: Lang): string {
  if (usd > 0 && usd < 0.0001) return `< ${(0.0001).toLocaleString(lang, { maximumSignificantDigits: 1 })} USD`;
  return `${usd.toLocaleString(lang, usd < 0.1 ? { maximumSignificantDigits: 2 } : { minimumFractionDigits: 2, maximumFractionDigits: 2 })} USD`;
}

export const LangContext = createContext<Lang>("es");

export function useTexts() {
  const lang = useContext(LangContext);
  return { t: texts[lang], lang, size: (n: number) => formatSize(n, lang), count: (n: number) => n.toLocaleString(lang) };
}

/** `at` is in seconds since 1970. */
export function formatDate(at: number, lang: Lang): string {
  return new Intl.DateTimeFormat(lang, { dateStyle: "medium", timeStyle: "short" }).format(at * 1000);
}
