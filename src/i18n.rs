use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/i18n_generated.rs"));

static ACTIVE_LOCALE: OnceLock<Option<String>> = OnceLock::new();

pub fn tr(msgid: &'static str) -> &'static str {
    let locale = ACTIVE_LOCALE.get_or_init(resolve_active_locale);
    if let Some(loc) = locale.as_deref()
        && let Some(found) = translate_for_locale(loc, msgid)
    {
        return found;
    }
    strip_mnemonic_static(msgid)
}

fn translate_for_locale(loc: &str, msgid: &str) -> Option<&'static str> {
    if let Some(found) = lookup_po(loc, msgid) {
        return Some(found);
    }
    if let Some(found) = lookup_fallback(loc, msgid) {
        return Some(found);
    }
    if let Some((base, _)) = loc.split_once('_') {
        if let Some(found) = lookup_po(base, msgid) {
            return Some(found);
        }
        if let Some(found) = lookup_fallback(base, msgid) {
            return Some(found);
        }
    }
    None
}

fn lookup_fallback(locale: &str, msgid: &str) -> Option<&'static str> {
    match locale {
        "pt_BR" | "pt" => match msgid {
            "About" => Some("Sobre"),
            "All items in the Trash will be permanently lost." => {
                Some("Todos os itens da Lixeira serão perdidos permanentemente.")
            }
            "Always Use Location Entry" => Some("Sempre usar barra de endereço editável"),
            "Appearance" => Some("Aparência"),
            "Applications" => Some("Aplicativos"),
            "Are you sure you want to permanently delete" => {
                Some("Tem certeza que deseja excluir permanentemente")
            }
            "Bookmark This Location" => Some("Adicionar este local aos marcadores"),
            "Bookmark added" => Some("Marcador adicionado"),
            "Bookmarks" => Some("Marcadores"),
            "Calculating…" => Some("Calculando…"),
            "Choose Image…" => Some("Escolher imagem…"),
            "Computer" => Some("Computador"),
            "Confirm Permanent Deletion" => Some("Confirmar exclusão permanente"),
            "Copied" => Some("Copiado"),
            "Dark" => Some("Escuro"),
            "Default Sort Order" => Some("Ordenação padrão"),
            "Default View" => Some("Visualização padrão"),
            "Deleted permanently" => Some("Excluído permanentemente"),
            "Device ejected" => Some("Dispositivo ejetado"),
            "Double Click" => Some("Clique duplo"),
            "Downloads" => Some(if locale == "pt" {
                "Transferências"
            } else {
                "Downloads"
            }),
            "Duplicate" => Some("Duplicar"),
            "Edit" => Some("Editar"),
            "Editing" => Some("Edição"),
            "Enter location path…" => Some("Digite o caminho do local…"),
            "File System" => Some("Sistema de arquivos"),
            "Folder Color" => Some("Cor da pasta"),
            "Folder Icon" => Some("Ícone da pasta"),
            "Folder name" => Some("Nome da pasta"),
            "Full Screen" => Some("Tela cheia"),
            "Go" => Some("Ir"),
            "Grid" => Some("Grade"),
            "Hardware-accelerated GPU UI framework used to render the entire interface." => Some(
                "Framework de interface acelerado por GPU usado para renderizar toda a interface.",
            ),
            "Help" => Some("Ajuda"),
            "Items in Trash can be restored or permanently deleted." => {
                Some("Itens na Lixeira podem ser restaurados ou excluídos permanentemente.")
            }
            "Keep Both" => Some("Manter ambos"),
            "Keyboard Shortcuts" => Some("Atalhos de teclado"),
            "Light" => Some("Claro"),
            "Memory-safe systems programming language powering file operations and native platform bindings." => {
                Some(
                    "Linguagem de programação de sistemas segura em memória que alimenta operações de arquivos e integrações nativas.",
                )
            }
            "Lowercase" => Some("minúsculas"),
            "List" => Some("Lista"),
            "Location not found" => Some("Local não encontrado"),
            "Locations" => Some("Locais"),
            "Moved to Trash" => Some("Movido para a lixeira"),
            "Moved" => Some("Movido"),
            "Open in Terminal" => Some("Abrir no Terminal"),
            "Pictures" => Some("Imagens"),
            "Preview image files directly in Grid View" => {
                Some("Pré-visualizar imagens diretamente na visualização em grade")
            }
            "Protected system folder cannot be modified or deleted" => {
                Some("Pasta protegida do sistema não pode ser modificada ou excluída")
            }
            "Quick Access" => Some("Acesso rápido"),
            "Replace existing item?" => Some("Substituir item existente?"),
            "Replacing with" => Some("Substituindo por"),
            "Restore" => Some("Restaurar"),
            "Restore from Trash" => Some("Restaurar da lixeira"),
            "Restored" => Some("Restaurado"),
            "Reversed Order" => Some("Ordem inversa"),
            "Search and Behavior" => Some("Pesquisa e comportamento"),
            "Search files…" => Some("Pesquisar arquivos…"),
            "Show editable path bar instead of breadcrumb buttons" => {
                Some("Mostrar campo de texto do caminho em vez dos botões de navegação")
            }
            "Single Click" => Some("Clique único"),
            "Source Code" => Some("Código-fonte"),
            "Style" => Some("Estilo"),
            "System" => Some("Sistema"),
            "Tabs" => Some("Abas"),
            "Tagged folders on macOS are starred automatically. Remove the tag in Finder to unstar." => {
                Some(
                    "Pastas com etiqueta no macOS são favoritadas automaticamente. Remova a etiqueta no Finder para desfavoritar.",
                )
            }
            "Technologies" => Some("Tecnologias"),
            "Text Document" => Some("Documento de texto"),
            "Title Case" => Some("Iniciais"),
            "Toggle Sidebar" => Some("Alternar barra lateral"),
            "Trash emptied" => Some("Lixeira esvaziada"),
            "Unable to Open Location" => Some("Não foi possível abrir o local"),
            "Unable to eject" => Some("Não foi possível ejetar"),
            "Uppercase" => Some("MAIÚSCULAS"),
            "items" => Some("itens"),
            "selected" => Some("selecionados"),
            "Apply to All" => Some("Aplicar a Tudo"),
            "A folder named “%s” already exists in this location. Do you want to replace it with the one you’re copying?" => {
                Some(
                    "Já existe uma pasta com o nome “%s” nesta localização. Deseja substituí-la pela pasta que você está copiando?",
                )
            }
            "A folder named “%s” already exists in this location. Do you want to replace it with the one you’re moving?" => {
                Some(
                    "Já existe uma pasta com o nome “%s” nesta localização. Deseja substituí-la pela pasta que você está movendo?",
                )
            }
            "An item named “%s” already exists in this location. Do you want to replace it with the one you’re copying?" => {
                Some(
                    "Já existe um item com o nome “%s” nesta localização. Deseja substituí-lo pelo item que você está copiando?",
                )
            }
            "An item named “%s” already exists in this location. Do you want to replace it with the one you’re moving?" => {
                Some(
                    "Já existe um item com o nome “%s” nesta localização. Deseja substituí-lo pelo item que você está movendo?",
                )
            }
            _ => None,
        },
        "es" => match msgid {
            "About" => Some("Acerca de"),
            "All items in the Trash will be permanently lost." => {
                Some("Todos los elementos de la Papelera se perderán permanentemente.")
            }
            "Always Use Location Entry" => Some("Usar siempre la barra de dirección editable"),
            "Appearance" => Some("Apariencia"),
            "Applications" => Some("Aplicaciones"),
            "Are you sure you want to permanently delete" => {
                Some("¿Está seguro de que desea eliminar permanentemente")
            }
            "Bookmark This Location" => Some("Añadir esta ubicación a marcadores"),
            "Bookmark added" => Some("Marcador añadido"),
            "Bookmarks" => Some("Marcadores"),
            "Calculating…" => Some("Calculando…"),
            "Choose Image…" => Some("Elegir imagen…"),
            "Computer" => Some("Equipo"),
            "Confirm Permanent Deletion" => Some("Confirmar eliminación permanente"),
            "Copied" => Some("Copiado"),
            "Dark" => Some("Oscuro"),
            "Default Sort Order" => Some("Orden predeterminado"),
            "Default View" => Some("Vista predeterminada"),
            "Deleted permanently" => Some("Eliminado permanentemente"),
            "Device ejected" => Some("Dispositivo expulsado"),
            "Double Click" => Some("Doble clic"),
            "Downloads" => Some("Descargas"),
            "Duplicate" => Some("Duplicar"),
            "Edit" => Some("Editar"),
            "Editing" => Some("Edición"),
            "Enter location path…" => Some("Introduzca la ruta de la ubicación…"),
            "File System" => Some("Sistema de archivos"),
            "Folder Color" => Some("Color de la carpeta"),
            "Folder Icon" => Some("Icono de la carpeta"),
            "Folder name" => Some("Nombre de la carpeta"),
            "Full Screen" => Some("Pantalla completa"),
            "Go" => Some("Ir"),
            "Grid" => Some("Cuadrícula"),
            "Hardware-accelerated GPU UI framework used to render the entire interface." => Some(
                "Framework de interfaz acelerado por GPU usado para renderizar toda la interfaz.",
            ),
            "Help" => Some("Ayuda"),
            "Items in Trash can be restored or permanently deleted." => {
                Some("Los elementos de la Papelera se pueden restaurar o eliminar permanentemente.")
            }
            "Keep Both" => Some("Conservar ambos"),
            "Keyboard Shortcuts" => Some("Atajos de teclado"),
            "Light" => Some("Claro"),
            "Memory-safe systems programming language powering file operations and native platform bindings." => {
                Some(
                    "Lenguaje de programación de sistemas seguro en memoria que impulsa las operaciones de archivos y los enlaces nativos de plataforma.",
                )
            }
            "Lowercase" => Some("minúsculas"),
            "List" => Some("Lista"),
            "Location not found" => Some("Ubicación no encontrada"),
            "Locations" => Some("Ubicaciones"),
            "Moved to Trash" => Some("Movido a la Papelera"),
            "Moved" => Some("Movido"),
            "Open in Terminal" => Some("Abrir en Terminal"),
            "Pictures" => Some("Imágenes"),
            "Preview image files directly in Grid View" => {
                Some("Previsualizar imágenes directamente en la vista de cuadrícula")
            }
            "Protected system folder cannot be modified or deleted" => {
                Some("La carpeta protegida del sistema no se puede modificar ni eliminar")
            }
            "Quick Access" => Some("Acceso rápido"),
            "Replace existing item?" => Some("¿Reemplazar elemento existente?"),
            "Replacing with" => Some("Reemplazando con"),
            "Restore" => Some("Restaurar"),
            "Restore from Trash" => Some("Restaurar de la Papelera"),
            "Restored" => Some("Restaurado"),
            "Reversed Order" => Some("Orden inverso"),
            "Search and Behavior" => Some("Búsqueda y comportamiento"),
            "Search files…" => Some("Buscar archivos…"),
            "Show editable path bar instead of breadcrumb buttons" => {
                Some("Mostrar la barra de ruta editable en lugar de los botones de navegación")
            }
            "Single Click" => Some("Un solo clic"),
            "Source Code" => Some("Código fuente"),
            "Style" => Some("Estilo"),
            "System" => Some("Sistema"),
            "Tabs" => Some("Pestañas"),
            "Tagged folders on macOS are starred automatically. Remove the tag in Finder to unstar." => {
                Some(
                    "Las carpetas con etiqueta en macOS se destacan automáticamente. Quita la etiqueta en Finder para quitar la estrella.",
                )
            }
            "Technologies" => Some("Tecnologías"),
            "Text Document" => Some("Documento de texto"),
            "Title Case" => Some("Iniciais"),
            "Toggle Sidebar" => Some("Alternar barra lateral"),
            "Trash emptied" => Some("Papelera vaciada"),
            "Unable to Open Location" => Some("No se pudo abrir la ubicación"),
            "Unable to eject" => Some("No se pudo expulsar"),
            "Uppercase" => Some("MAYÚSCULAS"),
            "items" => Some("elementos"),
            "selected" => Some("seleccionados"),
            "Apply to All" => Some("Aplicar a todo"),
            "A folder named “%s” already exists in this location. Do you want to replace it with the one you’re copying?" => {
                Some(
                    "Ya existe una carpeta llamada “%s” en esta ubicación. ¿Deseas reemplazarla por la que estás copiando?",
                )
            }
            "A folder named “%s” already exists in this location. Do you want to replace it with the one you’re moving?" => {
                Some(
                    "Ya existe una carpeta llamada “%s” en esta ubicación. ¿Deseas reemplazarla por la que estás moviendo?",
                )
            }
            "An item named “%s” already exists in this location. Do you want to replace it with the one you’re copying?" => {
                Some(
                    "Ya existe un elemento llamado “%s” en esta ubicación. ¿Deseas reemplazarlo por el que estás copiando?",
                )
            }
            "An item named “%s” already exists in this location. Do you want to replace it with the one you’re moving?" => {
                Some(
                    "Ya existe un elemento llamado “%s” en esta ubicación. ¿Deseas reemplazarlo por el que estás moviendo?",
                )
            }
            _ => None,
        },
        _ => None,
    }
}

fn clean_mnemonic(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '_' {
            if chars.peek() == Some(&'_') {
                out.push('_');
                chars.next();
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn strip_mnemonic_static(s: &'static str) -> &'static str {
    if !s.contains('_') {
        return s;
    }
    Box::leak(clean_mnemonic(s).into_boxed_str())
}

fn resolve_active_locale() -> Option<String> {
    let raw = detect_locale();
    let normalized = normalize_locale(&raw);
    if normalized.is_empty()
        || normalized.starts_with("en_US")
        || normalized == "en"
        || normalized == "C"
    {
        return None;
    }
    Some(normalized)
}

fn normalize_locale(raw: &str) -> String {
    let without_encoding = raw.split('.').next().unwrap_or(raw);
    let without_mod = without_encoding
        .split('@')
        .next()
        .unwrap_or(without_encoding);
    without_mod.trim().replace('-', "_")
}

fn detect_locale() -> String {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(key)
            && !val.trim().is_empty()
            && val != "C"
            && val != "POSIX"
        {
            return val;
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("defaults")
            .args(["read", "-g", "AppleLocale"])
            .output()
            && out.status.success()
        {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() {
                return s;
            }
        }
        if let Ok(out) = std::process::Command::new("defaults")
            .args(["read", "-g", "AppleLanguages"])
            .output()
            && out.status.success()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let cleaned = line
                    .trim()
                    .trim_matches(|c| c == '"' || c == ',' || c == '(' || c == ')');
                if !cleaned.is_empty() {
                    return cleaned.to_string();
                }
            }
        }
    }

    "en_US".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_po_lookup_works_for_pt_br() {
        assert_eq!(
            translate_for_locale("pt_BR", "Preferences"),
            Some("Preferências")
        );
        assert_eq!(translate_for_locale("pt_BR", "Home"), Some("Pasta pessoal"));
        assert_eq!(translate_for_locale("pt_BR", "Copy"), Some("Copiar"));
        assert_eq!(translate_for_locale("pt_BR", "Duplicate"), Some("Duplicar"));
        assert_eq!(translate_for_locale("pt_BR", "Pictures"), Some("Imagens"));
        assert_eq!(translate_for_locale("pt_BR", "Locations"), Some("Locais"));
    }

    #[test]
    fn translations_work_for_es_and_en_fallback() {
        assert_eq!(translate_for_locale("es_ES", "Duplicate"), Some("Duplicar"));
        assert_eq!(translate_for_locale("es_ES", "Pictures"), Some("Imágenes"));
        assert_eq!(
            translate_for_locale("es_ES", "Locations"),
            Some("Ubicaciones")
        );
        assert_eq!(translate_for_locale("es_ES", "Copy"), Some("Copiar"));
        assert_eq!(strip_mnemonic_static("_Duplicate"), "Duplicate");
    }

    #[test]
    fn mnemonic_stripping_preserves_double_underscore() {
        assert_eq!(clean_mnemonic("_New Folder"), "New Folder");
        assert_eq!(clean_mnemonic("Move to _Trash"), "Move to Trash");
        assert_eq!(clean_mnemonic("foo__bar"), "foo_bar");
    }
}
