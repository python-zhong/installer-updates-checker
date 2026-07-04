// ── Source schema types (matching Rust backend) ──────────────────────────────

export interface ParamHint {
    name: string;
    param_type: string;
    required: boolean;
    choices: string[];
    description: string;
    template_key: boolean;
}

export interface SourceSchema {
    kind: string;
    description: string;
    params: ParamHint[];
}
