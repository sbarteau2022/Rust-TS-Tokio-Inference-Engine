// P-C8 negative check: --strict must reject each of these. If tsc accepts this file, the
// check is not working.
import type { Reading } from "../../../bindings/prediction-operator/Reading";
import type { Status } from "../../../bindings/prediction-operator/Status";

export const badStatus: Status = "panicking";
export const badId: Reading["seq_id"] = 18446744073709551615;
export const badMu: Reading["mu"] = undefined;
