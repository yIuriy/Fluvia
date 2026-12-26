// Rodar: npm test
import test from "node:test";
import assert from "node:assert/strict";
import { groupAlerts } from "./alert-groups.js";

const a = (id, source, event, level, start = null, end = null) => ({ id, source, event, level, start, end });
const ids = (items) => groupAlerts(items).map((g) => g.map((x) => x.id).join("+"));

test("a mesma cheia em fontes diferentes vira um grupo, com o mais grave na frente", () => {
  assert.deepEqual(
    ids([
      a("dc", "Defesa Civil", "Inundações", 3, 10, 50),
      a("ce", "CEMADEN", "Risco de inundação ou alagamento", 2),
      a("rio", "ANA", "Rio na cota de alerta", 2, 20),
    ]),
    ["dc+ce+rio"],
  );
});

test("perigos graves diferentes ficam separados", () => {
  assert.deepEqual(
    ids([a("i", "Defesa Civil", "Inundações", 3, 1, 9), a("d", "CEMADEN", "Risco de deslizamento", 2), a("v", "Defesa Civil", "Vendaval", 2, 1, 9)]),
    ["i", "d", "v"],
  );
});

test("horários diferentes: só os leves se juntam", () => {
  assert.deepEqual(ids([a("1", "INMET", "Tempestade", 1, 1, 2), a("2", "INMET", "Tempestade", 1, 5, 6)]), ["1+2"]);
  assert.deepEqual(ids([a("1", "INMET", "Tempestade", 3, 5, 6), a("2", "INMET", "Tempestade", 2, 1, 2)]), ["1", "2"]);
  assert.deepEqual(ids([a("1", "INMET", "Tempestade", 2, 5, 6), a("2", "INMET", "Tempestade", 1, 1, 2)]), ["1", "2"]);
});
