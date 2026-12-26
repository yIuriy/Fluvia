// Junta alertas do mesmo perigo para o Painel mostrar cada um uma vez só.
// Regra de segurança: só junta quando é claramente o mesmo perigo; na dúvida, ficam separados.

const plain = (s) =>
  s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase().trim();

/** Cheia tem nomes diferentes em cada fonte; os outros perigos só se juntam com nome igual. */
function hazard(a) {
  // Fonte ANA = cota do rio.
  return a.source === "ANA" || /inunda|enchente|alagament|enxurrada/.test(plain(a.event)) ? "cheia" : plain(a.event);
}

// Sem início ou fim informado = vale agora, sem prazo.
const overlap = (a, b) =>
  (a.start ?? 0) < (b.end ?? Infinity) && (b.start ?? 0) < (a.end ?? Infinity);

/**
 * Recebe os alertas do mais grave ao mais leve e devolve grupos na mesma ordem.
 * O primeiro alerta de cada grupo é o mais grave. Alertas em horários diferentes só se juntam
 * se os dois forem leves (ex.: tempestade em 4 dias seguidos).
 */
export function groupAlerts(items) {
  const groups = [];
  for (const a of items) {
    const group = groups.find(
      ([head]) => hazard(head) === hazard(a) && (overlap(head, a) || (head.level === 1 && a.level === 1)),
    );
    if (group) group.push(a);
    else groups.push([a]);
  }
  return groups;
}
