//! Diferença linha a linha entre dois textos, para revisar propostas.

/// Uma linha do resultado da comparação.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffLine {
    Same(String),
    Added(String),
    Removed(String),
}

/// Acima disso (linhas antigas × novas, sem contar prefixo e sufixo iguais) a comparação
/// fina fica cara; mostramos tudo como removido e adicionado.
const MAX_CELLS: usize = 4_000_000;

/// Compara `old` e `new` linha a linha (maior subsequência comum).
pub fn diff_lines(old: &str, new: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suffix = a[prefix..].iter().rev().zip(b[prefix..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (am, bm) = (&a[prefix..a.len() - suffix], &b[prefix..b.len() - suffix]);

    let mut out: Vec<DiffLine> = a[..prefix].iter().map(|l| DiffLine::Same(l.to_string())).collect();
    if am.len().saturating_mul(bm.len()) > MAX_CELLS {
        out.extend(am.iter().map(|l| DiffLine::Removed(l.to_string())));
        out.extend(bm.iter().map(|l| DiffLine::Added(l.to_string())));
    } else {
        out.extend(lcs_diff(am, bm));
    }
    out.extend(a[a.len() - suffix..].iter().map(|l| DiffLine::Same(l.to_string())));
    out
}

fn lcs_diff(a: &[&str], b: &[&str]) -> Vec<DiffLine> {
    let (n, m) = (a.len(), b.len());
    let w = m + 1;
    let mut t = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i * w + j] = if a[i] == b[j] {
                t[(i + 1) * w + j + 1] + 1
            } else {
                t[(i + 1) * w + j].max(t[i * w + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::with_capacity(n + m);
    while i < n && j < m {
        if a[i] == b[j] {
            out.push(DiffLine::Same(a[i].to_string()));
            i += 1;
            j += 1;
        } else if t[(i + 1) * w + j] >= t[i * w + j + 1] {
            out.push(DiffLine::Removed(a[i].to_string()));
            i += 1;
        } else {
            out.push(DiffLine::Added(b[j].to_string()));
            j += 1;
        }
    }
    out.extend(a[i..].iter().map(|l| DiffLine::Removed(l.to_string())));
    out.extend(b[j..].iter().map(|l| DiffLine::Added(l.to_string())));
    out
}

/// Formato "unificado" (como o `git diff`), com `context` linhas iguais ao redor de cada
/// mudança. Devolve texto vazio se os textos forem iguais.
pub fn unified(old: &str, new: &str, context: usize) -> String {
    let lines = diff_lines(old, new);
    let changed: Vec<usize> =
        lines.iter().enumerate().filter(|(_, l)| !matches!(l, DiffLine::Same(_))).map(|(i, _)| i).collect();
    if changed.is_empty() {
        return String::new();
    }
    // Agrupa mudanças próximas em blocos (hunks).
    let mut groups: Vec<(usize, usize)> = Vec::new();
    for &c in &changed {
        let start = c.saturating_sub(context);
        let end = (c + context + 1).min(lines.len());
        match groups.last_mut() {
            Some(g) if start <= g.1 => g.1 = end,
            _ => groups.push((start, end)),
        }
    }
    // Número da linha (antiga e nova) no início de cada posição.
    let mut old_no = vec![0usize; lines.len() + 1];
    let mut new_no = vec![0usize; lines.len() + 1];
    for (i, l) in lines.iter().enumerate() {
        old_no[i + 1] = old_no[i] + usize::from(!matches!(l, DiffLine::Added(_)));
        new_no[i + 1] = new_no[i] + usize::from(!matches!(l, DiffLine::Removed(_)));
    }
    let mut out = String::new();
    for (s, e) in groups {
        let (old_len, new_len) = (old_no[e] - old_no[s], new_no[e] - new_no[s]);
        let old_start = if old_len == 0 { old_no[s] } else { old_no[s] + 1 };
        let new_start = if new_len == 0 { new_no[s] } else { new_no[s] + 1 };
        out.push_str(&format!("@@ -{old_start},{old_len} +{new_start},{new_len} @@\n"));
        for l in &lines[s..e] {
            let (p, text) = match l {
                DiffLine::Same(t) => (' ', t),
                DiffLine::Added(t) => ('+', t),
                DiffLine::Removed(t) => ('-', t),
            };
            out.push(p);
            out.push_str(text);
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textos_iguais_nao_tem_diferenca() {
        assert_eq!(unified("a\nb\n", "a\nb\n", 3), "");
    }

    #[test]
    fn insercao_remocao_e_troca() {
        let d = diff_lines("a\nb\nc", "a\nx\nc\nd");
        assert_eq!(
            d,
            vec![
                DiffLine::Same("a".into()),
                DiffLine::Removed("b".into()),
                DiffLine::Added("x".into()),
                DiffLine::Same("c".into()),
                DiffLine::Added("d".into()),
            ]
        );
    }

    #[test]
    fn formato_unificado_com_contexto() {
        let old = (1..=20).map(|i| format!("linha {i}")).collect::<Vec<_>>().join("\n");
        let new = old.replace("linha 3", "linha três").replace("linha 18", "linha dezoito");
        let u = unified(&old, &new, 1);
        assert_eq!(u.matches("@@").count(), 4, "dois blocos separados:\n{u}");
        assert!(u.starts_with("@@ -2,3 +2,3 @@\n linha 2\n-linha 3\n+linha três\n linha 4\n"), "{u}");
        assert!(u.contains("@@ -17,3 +17,3 @@"), "{u}");
    }

    #[test]
    fn arquivo_novo_mostra_tudo_adicionado() {
        let u = unified("", "um\ndois\n", 3);
        assert_eq!(u, "@@ -0,0 +1,2 @@\n+um\n+dois\n");
    }

    #[test]
    fn textos_enormes_usam_o_caminho_simples() {
        let old: String = (0..3000).map(|i| format!("a{i}\n")).collect();
        let new: String = (0..3000).map(|i| format!("b{i}\n")).collect();
        let d = diff_lines(&old, &new);
        assert_eq!(d.len(), 6000);
        assert!(matches!(d[0], DiffLine::Removed(_)));
    }
}
