import { useState, useEffect, useMemo } from "react";
import {
  type SourceSchema,
  loadSchemas,
  getCachedSchemas,
  SOURCE_KINDS,
  SOURCE_PARAMS,
  REQUIRED_PARAMS,
  BOOLEAN_PARAMS,
  OBJECT_PARAMS,
  NUMBER_PARAMS,
} from "../constants/sourceKinds";

export interface SourceKindsData {
  loading: boolean;
  schemas: SourceSchema[] | null;
  kinds: string[];
  sourceParams: Record<string, string[]>;
  requiredParams: Record<string, string[]>;
  booleanParams: Set<string>;
  objectParams: Set<string>;
  numberParams: Set<string>;
}

export function useSourceKinds(): SourceKindsData {
  const [schemas, setSchemas] = useState<SourceSchema[] | null>(getCachedSchemas);

  useEffect(() => {
    if (!getCachedSchemas()) {
      loadSchemas().then(setSchemas).catch(() => {});
    }
  }, []);

  return useMemo(() => {
    if (schemas) {
      const kinds = schemas.map((s) => s.kind);
      const sourceParams: Record<string, string[]> = {};
      const requiredParams: Record<string, string[]> = {};
      const booleanParams = new Set<string>();
      const objectParams = new Set<string>();
      const numberParams = new Set<string>();
      for (const s of schemas) {
        sourceParams[s.kind] = s.params.map((p) => p.name);
        requiredParams[s.kind] = s.params.filter((p) => p.required).map((p) => p.name);
        for (const p of s.params) {
          if (p.param_type === "Bool") booleanParams.add(p.name);
          else if (p.param_type === "Json") objectParams.add(p.name);
          else if (p.param_type === "Number") numberParams.add(p.name);
        }
      }
      return { loading: false, schemas, kinds, sourceParams, requiredParams, booleanParams, objectParams, numberParams };
    }

    return {
      loading: true,
      schemas: null,
      kinds: SOURCE_KINDS,
      sourceParams: SOURCE_PARAMS,
      requiredParams: REQUIRED_PARAMS,
      booleanParams: BOOLEAN_PARAMS,
      objectParams: OBJECT_PARAMS,
      numberParams: NUMBER_PARAMS,
    };
  }, [schemas]);
}
