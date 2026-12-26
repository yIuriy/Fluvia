const MAPAS = {
  radar: ['radar', 'Onde está chovendo agora e como a chuva andou nas últimas 2 horas.'],
  ir: ['infravermelho', 'Temperatura do topo das nuvens. Quanto mais fria, mais alta e carregada a tempestade. Funciona de dia e de noite.'],
  clouds: ['nuvens', 'Imagem do satélite GOES-East, com 30 minutos a 1 hora de atraso.'],
  temp: ['temperatura do solo', 'Temperatura do solo ou do ar, de agora até 24 horas à frente.'],
  soil: ['umidade do solo', 'Quanto de água já há no solo. Solo encharcado absorve menos chuva. Atraso de cerca de 3 dias.'],
};
const mapa = document.getElementById('mapa'), legenda = document.getElementById('legenda');
const botoes = [...document.querySelectorAll('[data-m]')];
for (const b of botoes) b.addEventListener('click', () => {
  const [nome, texto] = MAPAS[b.dataset.m];
  mapa.src = `img/mapa-${b.dataset.m}.jpg`;
  mapa.alt = `Mapa de ${nome} no Fluvia, centrado em Porto Alegre`;
  legenda.textContent = texto;
  for (const o of botoes) o.setAttribute('aria-pressed', o === b);
});

// Toca sozinho só em tela grande, sem economia de dados e sem pedido de menos movimento.
const filme = document.getElementById('filme');
if (matchMedia('(min-width: 900px) and (prefers-reduced-motion: no-preference)').matches && !navigator.connection?.saveData)
  filme.play().catch(() => {});
