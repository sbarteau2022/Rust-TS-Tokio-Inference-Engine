// P-C8 consumer: uses every generated prediction-operator type under --strict.
// Type-checked only (tsc --noEmit); never run. Logic stays in Rust.
import type { Bases } from "../../../bindings/prediction-operator/Bases";
import type { ConvState } from "../../../bindings/prediction-operator/ConvState";
import type { DefTags } from "../../../bindings/prediction-operator/DefTags";
import type { Direction } from "../../../bindings/prediction-operator/Direction";
import type { ElleParityRecord } from "../../../bindings/prediction-operator/ElleParityRecord";
import type { ObservationReceipt } from "../../../bindings/prediction-operator/ObservationReceipt";
import type { Reading } from "../../../bindings/prediction-operator/Reading";
import type { SkipReason } from "../../../bindings/prediction-operator/SkipReason";
import type { Status } from "../../../bindings/prediction-operator/Status";

const tags: DefTags = { conv_def: "asym_logodds_v1", obs_def: "spec_accept_dev_v2", op_def: "pred_op_v2", policy_version: 7 };
const bases: Bases = { l_base: 16, lanes_base: 4 };
const conv: ConvState = { z: -0.3, step: "18446744073709551615", dev_scale: 0.1 };
const reading: Reading = {
  seq_id: "18446744073709551615", key: "ab".repeat(32), tags, step: "3", z: -0.3, kappa: 0.4256,
  z_q: "-644245094", kappa_q: "913872300", status: "holding", l_cap: 13, lanes_cap: 3, mu: null,
};
const skip: SkipReason = "rollback_failure";
const dir: Direction = "strain";
const receipt: ObservationReceipt = {
  seq_id: "1", step_plan_id: "2", step_receipt: "00".repeat(32), key: "ab".repeat(32), tags,
  drafted: 8, accepted: 0, observed: false, skip_reason: skip, first_observation: false,
  q: 0, mu_prev: 0, e: 0, w: 0, dir: null, z_prev: 0, z: 0, z_q: "0", kappa_q: "0", status: null,
  l_cap: 16, lanes_cap: 4, operator_ns: "1152921504606846976", step: "0", mu: 0, receipt_digest: "cd".repeat(32),
};
const parity: ElleParityRecord = {
  path_id: 7, price: 422.04, z: -0.37, step: "15", dev_scale: 0.0174, prev_price: 422.04, kappa: 0.408,
  status: "holding", target_fraction: 0.816, trim: 17, kappa_ulps: 2,
};

function capLabel(r: Reading): string {
  const s: Status = r.status;
  switch (s) {
    case "strained": return `strained ${r.l_cap}/${bases.l_base}`;
    case "holding": return `holding ${r.l_cap}`;
    case "charged": return `charged ${r.l_cap}`;
  }
}
// BigInt keeps 64-bit ids exact, which is why they are strings.
export const exact: bigint = BigInt(reading.seq_id) + BigInt(conv.step);
export const out = [capLabel(reading), receipt.receipt_digest, parity.kappa_ulps, dir];
