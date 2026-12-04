import type { MerlionView } from "./merlion-view.js";

/** Importing this module registers host-bound scroll steps and ordinary diagram interaction. */
export declare function steps(host: MerlionView, svg: SVGSVGElement): (() => void) | undefined;

export interface Step {
  diagram: string;
  mode: "set" | "path" | "all" | "reveal";
  tokens: string[];
}
export interface StepEdge { from: string; to: string; u?: boolean }
/** Pure attribute parser; null denotes invalid syntax. */
export declare function parseStep(text: string): Step | null;
/** Pure lit-set computation using the interaction model's source ids and edge-array indices. */
export declare function stepSet(
  step: Step,
  nodeIds: ReadonlySet<string>,
  adjacency: { out: ReadonlyMap<string, number[]>; inc: ReadonlyMap<string, number[]> },
  edges: StepEdge[],
  messageIndices?: number[],
): { nodes: Set<string>; edges: Set<number>; invalid: boolean };
