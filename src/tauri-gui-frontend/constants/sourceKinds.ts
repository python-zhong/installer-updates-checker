// ── Source schema types (matching Rust backend) ──────────────────────────────

export interface ParamHint {
    name: string;
    param_type: string;
    required: boolean;
    choices: string[];
    description: string;
}

export interface SourceSchema {
    kind: string;
    description: string;
    params: ParamHint[];
}
