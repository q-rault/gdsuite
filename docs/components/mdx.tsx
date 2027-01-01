import defaultMdxComponents from 'fumadocs-ui/mdx';
import { Accordion, Accordions } from 'fumadocs-ui/components/accordion';
import { Step, Steps } from 'fumadocs-ui/components/steps';
import { Tab, Tabs } from 'fumadocs-ui/components/tabs';
import type { MDXComponents } from 'mdx/types';
import { AnnotatedShot } from '@/components/annotated-shot';
import { BeforeAfter } from '@/components/before-after';
import { CommandSummary } from '@/components/command-summary';
import { DiagnosticCatalog } from '@/components/diagnostic-catalog';
import { Download } from '@/components/download';
import { Fidelity } from '@/components/fidelity';
import { GodotApiChanges, ProblemExample, WarningList } from '@/components/godot-reference';
import { Playground } from '@/components/playground';
import { PlaygroundLink } from '@/components/playground-link';
import { ToolMap } from '@/components/tool-map';

export function getMDXComponents(components?: MDXComponents) {
  return {
    ...defaultMdxComponents,
    Accordion,
    Accordions,
    AnnotatedShot,
    BeforeAfter,
    CommandSummary,
    DiagnosticCatalog,
    Download,
    Fidelity,
    GodotApiChanges,
    Playground,
    PlaygroundLink,
    ProblemExample,
    Step,
    Steps,
    Tabs,
    Tab,
    ToolMap,
    WarningList,
    ...components,
  } satisfies MDXComponents;
}

export const useMDXComponents = getMDXComponents;

declare global {
  type MDXProvidedComponents = ReturnType<typeof getMDXComponents>;
}
