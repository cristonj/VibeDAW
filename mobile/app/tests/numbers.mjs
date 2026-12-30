import test from "node:test";
import assert from "node:assert/strict";
import { wholeNumber } from "../src/numbers.ts";

test("tempo and bar fields accept localized digits and only whole numbers", () => {
  for (const input of ["120", " ١٢٠ ", "۱۲۰", "１２０"]) assert.equal(wholeNumber(input), 120);
  for (const input of ["", "1e2", "0x40", "+30", "9.5", "3,4", "1 0", "999999999999999999"])
    assert.ok(Number.isNaN(wholeNumber(input)));
});
