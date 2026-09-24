# Research note: Sub-query decomposition / question splitting for RAG & agentic retrieval

Scope: primary sources only (arXiv/ACL Anthology, official repos/docs). Compiled to inform a
"subquery skill" design for a wiki-RAG system. Items the original query list got wrong are
flagged under **Misattributions & corrections**.

## 1. Verified bibliography

### Papers — verified

| Citation | Identifier | Status |
|---|---|---|
| Press, Zhang, Min, Schmidt, Smith, Lewis. *Measuring and Narrowing the Compositionality Gap in Language Models* | arXiv:2210.03350; Findings of EMNLP 2023 (2023.findings-emnlp.378); code github.com/ofirpress/self-ask | ✅ real; **author list does NOT include Omar Khattab** (see corrections) |
| Khattab, Santhanam, Li, Hall, Liang, Potts, Zaharia. *Demonstrate-Search-Predict: Composing retrieval and language models for knowledge-intensive NLP* | arXiv:2212.14024; github.com/stanfordnlp/dsp | ✅ real, but a *different* paper than Press et al. (see corrections) |
| Fu, Wang, Zhang, Zhou, Yan. *Decomposing Complex Questions Makes Multi-Hop QA Easier and More Interpretable* | Findings of EMNLP 2021 (2021.findings-emnlp.17); arXiv:2110.13472; code github.com/furuiliu/RERC | ✅ real — this IS the RERC paper (see corrections) |
| Petcu et al. *Query Decomposition for RAG: Balancing Exploration-Exploitation* | EACL 2026 long paper (2026.eacl-long.322); arXiv:2510.18633 | ✅ real — the EACL attribution is correct |
| Min, Zhong, Zettlemoyer, Hajishirzi. *Multi-hop Reading Comprehension through Question Decomposition and Rescoring* (DecompRC) | ACL 2019 (P19-1613); arXiv:1906.02916 | ✅ real |
| Perez, Lewis, Yih, Cho, Kiela. *Unsupervised Question Decomposition for Question Answering* (ONUS) | EMNLP 2020 (2020.emnlp-main.713); arXiv:2002.09758; code facebookresearch/UnsupervisedDecomposition | ✅ real |
| Trivedi, Balasubramanian, Khot, Sabharwal. *Interleaving Retrieval with Chain-of-Thought Reasoning for Knowledge-Intensive Multi-Step Questions* (IRCoT) | ACL 2023; arXiv:2212.10509; code github.com/stonybrooknlp/ircot | ✅ real |
| Shao et al. *Enhancing Retrieval-Augmented LLMs with Iterative Retrieval-Generation Synergy* (Iter-RetGen) | Findings of EMNLP 2023; arXiv:2305.15294 | ✅ real |
| Jeong, Baek, Cho, Hwang, Park. *Adaptive-RAG: Learning to Adapt Retrieval-Augmented LLMs through Question Complexity* | NAACL 2024; arXiv:2403.14403; code github.com/starsuzi/Adaptive-RAG | ✅ real |
| Asai et al. *Self-RAG: Learning to Retrieve, Generate, and Critique through Self-Reflection* | ICLR 2024; arXiv:2310.11511 | ✅ real |
| Jin et al. *Search-R1: Training LLMs to Reason and Leverage Search Engines with RL* | arXiv:2503.09516; code github.com/PeterGriffinJin/Search-R1 | ✅ real |
| Li et al. *Search-o1: Agentic Search-Enhanced Large Reasoning Models* | arXiv:2501.05366; EMNLP 2025 main (2025.emnlp-main.276); code github.com/RUC-NLPIR/Search-o1 | ✅ real |
| *Do RAG Systems Cover What Matters? Evaluating and Optimizing Responses with Sub-Question Coverage* | arXiv:2410.15531 | ✅ real (eval-side, useful) |
| Petcu et al. *SubSearch: Intermediate Rewards for Unsupervised Guided Reasoning in Complex Retrieval* | arXiv preprint (staff.fnwi.uva.nl mirror) | ✅ real; follow-up to the EACL bandit paper — RL template supporting sequential AND parallel sub-query decomposition |

### Repos / docs — verified

| Artifact | Location |
|---|---|
| LlamaIndex `SubQuestionQueryEngine` | `llama-index-core/llama_index/core/query_engine/sub_question_query_engine.py` in run-llama/llama_index |
| LlamaIndex question generators | `llama-index-core/llama_index/core/question_gen/` (`llm_generators.py`, `prompts.py`, `output_parser.py`, `types.py`) |
| DSPy multi-hop pattern | `tests/examples/test_baleen.py` (`SimplifiedBaleen`); tutorial at dspy.ai/current/tutorials/multihop_search (`Hop` module) |
| NVIDIA recursive decomposition example | `NVIDIA/GenerativeAIExamples/RAG/examples/advanced_rag/query_decomposition_rag/` + docs nvidia.github.io/GenerativeAIExamples/0.7.0/query-decomposition.html |
| NVIDIA RAG Blueprint iterative decomposition | NVIDIA-AI-Blueprints/rag helm `values.yaml` (`ENABLE_QUERY_DECOMPOSITION`, `MAX_RECURSION_DEPTH`); docs.nvidia.com/rag/latest/query_decomposition.html |
| Agent Skills spec | github.com/anthropics/skills (`./spec`, `./skills`, `./template`); spec text at agentskills.io/specification |
| Anthropic agentic guidance | anthropic.com/engineering/building-effective-agents; anthropic.com/engineering/multi-agent-research-system |

### Misattributions & corrections in the original query list

1. **"Press et al., including Omar Khattab; the DSP paper"** — wrong on both counts. The
   compositionality-gap paper's method is **self-ask**, not DSP. Authors: Press, Zhang, Min,
   Schmidt, Smith, Lewis. DSP (Demonstrate-Search-Predict) is Khattab et al. arXiv:2212.14024 —
   a different paper whose abstract explicitly compares itself against "a contemporaneous
   self-ask pipeline" (claiming 80–290% relative gains over it).
   Sources: https://aclanthology.org/2023.findings-emnlp.378/ , https://arxiv.org/abs/2212.14024
2. **"Decomposing Complex Questions…" may be a misattribution** — it is NOT. The paper exists
   verbatim (Findings of EMNLP 2021, Fu et al.) and is exactly the Relation
   Extractor–Reader–Comparator (RERC) three-stage architecture described. Min et al. 2019 and
   Perez et al. 2020 are *additional* relevant papers, not the referent.
   Source: https://aclanthology.org/2021.findings-emnlp.17/
3. **"Query Decomposition for RAG: Balancing Exploration-Exploitation" may not exist** — it
   DOES, as EACL 2026 long paper 322 (arXiv:2510.18633, Petcu et al., UvA). It is a genuine
   bandit-formalized treatment of retrieval-depth allocation over sub-queries.
   Source: https://aclanthology.org/2026.eacl-long.322/ , https://arxiv.org/html/2510.18633
4. **`dspy.Baleen` as a maintained built-in** — not found in current DSPy. "Baleen" survives as
   the user-written `SimplifiedBaleen` example module in tests/docs, not a framework primitive.
   Current canonical pattern is a custom `dspy.Module` loop (or `dspy.ReAct`) tuned with
   `BootstrapFewShot`/`MIPROv2`.
   Source: https://github.com/stanfordnlp/dspy/blob/a2b01f34/tests/examples/test_baleen.py ,
   https://dspy.ai/current/tutorials/multihop_search/
5. **NVIDIA "query analyzer + independent vs dependent queries + reranker"** — the described
   pipeline best matches the **NVIDIA RAG Blueprint** (`ENABLE_QUERY_DECOMPOSITION`,
   `MAX_RECURSION_DEPTH`), whose documented algorithm includes "rewrite queries with
   accumulated context" (dependent sub-queries) and "retrieve and rank" (reranker). The
   GenerativeAIExamples repo artifact is a *recursive LangChain agent* example — related but
   a different mechanism. Both verified below.

## 2. Mechanism notes per source

### 2.1 self-ask — Press et al. 2022/2023 (arXiv:2210.03350)

- **Definition**: compositionality gap = fraction of multi-hop questions answered incorrectly
  *conditional on all sub-questions being answered correctly*.
- **Headline numbers**: on the authors' Compositional Celebrities (CC) dataset — 8.6k
  automatically-generated 2-hop questions across 17 categories — the gap stays "at a roughly
  constant ~40%" across GPT-3 sizes (Ada→Davinci); single-hop accuracy scales faster than
  multi-hop, so scale alone doesn't close it. text-davinci-002 answers 45.4% of 2-hop
  questions directly. Estimated gap: 42.9% ChatGPT, 23.0% GPT-4 (with a contamination caveat:
  CC was public before GPT-4).
  Sources: https://arxiv.org/html/2210.03350v3 , https://aclanthology.org/2023.findings-emnlp.378.pdf
- **Mechanism**: few-shot prompt with explicit scaffolds. The model emits, in order:
  `Are follow up questions needed here: Yes.` → `Follow up: <sub-question>` →
  `Intermediate answer: <answer>` → (repeat) → `So the final answer is: <answer>`.
  Verbatim exemplar prompt (from the repo's demo notebook / ofir.io):

  ```
  Question: Who lived longer, Muhammad Ali or Alan Turing?
  Are follow up questions needed here: Yes.
  Follow up: How old was Muhammad Ali when he died?
  Intermediate answer: Muhammad Ali was 74 years old when he died.
  Follow up: How old was Alan Turing when he died?
  Intermediate answer: Alan Turing was 41 years old when he died.
  So the final answer is: Muhammad Ali
  ```

- **Dependency structure**: strictly *sequential/dependent* — each follow-up can reference
  prior intermediate answers; the model itself decides when enough is known (implicit stop:
  emitting "So the final answer is").
- **Retrieval integration**: because follow-ups are parseable spans, the driver loop strips
  each `Follow up:` line, sends it to a search engine (SerpApi/Google in the paper), and
  pastes the result as `Intermediate answer:`. This is the first clean "sub-question →
  retriever → answer fed back into context" loop.
  Sources: https://github.com/ofirpress/self-ask/blob/main/self-ask_plus_search-engine_demo.ipynb ,
  https://ofir.io/Self-ask-prompting/

### 2.2 DSP — Khattab et al. 2022 (arXiv:2212.14024)

- Framework, not a single prompt: programs compose `demonstrate` (bootstrap pipeline-aware
  few-shot demos), `search` (RM queries), `predict` (LM calls). Multi-hop DSP programs write a
  hop loop: generate query → retrieve → generate next query conditioned on retrieved passages.
- Reported early-eval gains vs GPT-3.5 baselines: +37–120% vs vanilla LM, +8–39% vs
  retrieve-then-read, +80–290% vs self-ask pipeline (on their multi-hop tasks).
  Source: https://arxiv.gg/abs/2212.14024

### 2.3 RERC — Fu et al., Findings EMNLP 2021 (2021.findings-emnlp.17, arXiv:2110.13472)

- **Three stages** (the architecture described in the query list — confirmed real):
  1. *Relation Extractor*: extracts question subjects E={ei} and key relations R={ri} — two
     variants: **CRERC** (classifier mapping question text to dataset relations as prior
     knowledge) and **SRERC** (span extractor, unrestricted relation types).
  2. *Sub-question construction*: key design claim — "the complex question decomposition model
     does not need to generate complete sentence-type sub-questions… we only need to extract
     the key question subjects and question relations, and then construct them through
     templates." i.e., template instantiation from (subject, relation), not free generation.
  3. *Reader*: ALBERT answers each sub-question in turn; a "Query-aware Entity Tree Paragraph
     Screening" (QETPS) module filters paragraphs. Reader EM 0.940 / F1 0.958 reported.
  4. *Comparator*: aggregates the answer set A={ai}; performs numerical comparison and
     summary for comparison-type questions.
- Question types handled: Compositional, Inference, Comparison, Bridge-Comparison
  (2WikiMultiHopQA taxonomy). Note for the record: the "set intersection" the query list
  mentions is the *semantics* of bridge-comparison items (entity sets satisfying two
  constraints are intersected); RERC does not implement a literal set-intersection operator —
  the Comparator aggregates/compares sub-answer sets. Min et al. 2019 use "intersection" as an
  explicit reasoning type name.
- Result: joint F1 53.58 on 2WikiMultiHopQA leaderboard (SOTA at publication); supporting-fact
  F1 within 1.95 of human. Code: https://github.com/furuiliu/RERC
  Sources: https://aclanthology.org/2021.findings-emnlp.17/ ,
  https://arxiv.org/pdf/2110.13472v1.pdf

### 2.4 Bandit decomposition — Petcu et al., EACL 2026 (2026.eacl-long.322, arXiv:2510.18633)

- **Problem setting**: request Q decomposed into sub-queries {q1..qK}; each gets a ranked list
  of N documents; retrieval budget b < N·K; observe documents *one at a time*.
- **Formalization**: each sub-query = a bandit arm with unknown relevance distribution;
  posterior updated per observation. Thompson Sampling in two variants — discrete
  (Beta-Bernoulli, Algorithm 1) and continuous (Gaussian).
- **Reward**: "rank information" — reward for pulling arm a_t is average relevance over a
  local window of k documents down that arm's ranked list; plus a UCB exploration bonus
  (`c · log²(n+1)/n`, diverging for unseen arms → every sub-query tried ≥once); plus a
  diversity-aware penalty discouraging overlapping documents ("Bernoulli top-k UCB
  diversity-aware" reward).
- **Dataset**: NeuCLIR (Lawrie et al. 2025) with decomposable requests; sub-queries generated
  serially. Downstream task: long-form report generation.
- **Results**: +35% document-level precision, +15% α-nDCG vs baselines; better downstream
  long-form generation. Code at (anonymized) GitHub via 4open.science.
- **Significance**: the only primary source formalizing *how many documents per sub-query* and
  *when to stop pulling an arm* — i.e., stopping criteria as an explicit control problem
  rather than a fixed top-k.
  Source: https://arxiv.org/html/2510.18633 , https://aclanthology.org/2026.eacl-long.322.pdf

### 2.5 DecompRC — Min et al., ACL 2019 (arXiv:1906.02916, P19-1613)

- Decomposition recast as **span prediction** (copy + light edit of spans), not seq2seq
  generation → trainable with only **400 labeled examples**.
- Decomposes in parallel under a few fixed **reasoning types** (bridging, intersection,
  comparison); each sub-question answered by an off-the-shelf single-hop RC model; then a
  **global answer-aware rescorer** scores each candidate decomposition (sub-questions +
  answers + evidence) to pick the final answer.
- HotpotQA SOTA at publication: 70.57 F1 distractor / 43.26 F1 full-wiki; sub-questions double
  as explanation.
  Sources: https://aclanthology.org/P19-1613.pdf , https://arxiv.gg/abs/1906.02916

### 2.6 ONUS — Perez et al., EMNLP 2020 (arXiv:2002.09758, 2020.emnlp-main.713)

- Unsupervised decomposition: mine >10M questions from Common Crawl; build noisy
  "pseudo-decompositions" by embedding similarity (fasttext/tfidf/bert variants + entity
  replacement); train seq2seq (or unsupervised transduction) mapping one hard question → many
  simple sub-questions; sub-answers go to a **recomposition model** for the final answer.
- Improves HotpotQA especially on out-of-domain/adversarial splits; matches supervised
  decompositions while being more fluent; interpretability side-benefit.
  Sources: https://aclanthology.org/2020.emnlp-main.713.pdf ,
  https://github.com/facebookresearch/UnsupervisedDecomposition

### 2.7 Iterative/adaptive controls

- **IRCoT** (ACL 2023, arXiv:2212.10509): interleave CoT steps with retrieval — each generated
  reasoning sentence is the next retrieval query; loop ends when the chain emits the answer or
  hits a max-iteration cap (reference impl uses `max_iter=5`).
- **Iter-RetGen** (Findings EMNLP 2023, arXiv:2305.15294): fixed iteration count (e.g., 3);
  the model's *partial output* becomes the next round's retrieval context — no explicit
  sub-questions at all.
- **Adaptive-RAG** (NAACL 2024, arXiv:2403.14403): trains a query-complexity classifier
  routing each query to one of {no retrieval, single-step retrieval, multi-step/iterative
  retrieval} — the canonical "don't decompose easy queries" control.
- **Self-RAG** (ICLR 2024, arXiv:2310.11511): reflection tokens let the LM itself decide
  whether to retrieve and to critique retrieved passages.
- **Search-R1** (arXiv:2503.09516): RL over multi-turn search trajectories; the model learns
  when to issue `<search>` queries inside reasoning; retrieved-token masking stabilizes
  training; +24% (Qwen2.5-7B) over RAG baselines.
- **Search-o1** (arXiv:2501.05366, EMNLP 2025): agentic retrieval embedded in o1-style
  reasoning + a "Reason-in-Documents" module that compresses retrieved docs before injecting
  them back into the reasoning chain — a direct answer to the noise-injection problem.
- **SubSearch** (Petcu et al., arXiv preprint): RL-trained deep-search agent with
  *intermediate* (sub-query-level) rewards; its template explicitly allows both sequential
  and parallel decompositions depending on reasoning type.
  Sources: https://github.com/ather-techie/rag-interview-questions/blob/main/REFERENCES.md
  (bibliographic confirmation), https://arxiv.org/html/2503.09516 ,
  https://arxiv.org/html/2501.05366 ,
  https://staff.fnwi.uva.nl/m.derijke/wp-content/papercite-data/pdf/petcu-2026-subsearch-arxiv.pdf

### 2.8 LlamaIndex `SubQuestionQueryEngine`

- **File**: `llama-index-core/llama_index/core/query_engine/sub_question_query_engine.py`
  (actively maintained — partial-failure handling added in commit 6a8b91a / PR #20905).
- **Sub-question generation** (`llama-index-core/llama_index/core/question_gen/`):
  - `types.py`: `SubQuestion{sub_question: str, tool_name: str}`,
    `SubQuestionList{items: List[SubQuestion]}`, abstract `BaseQuestionGenerator.generate/
    agenerate(tools, query) -> List[SubQuestion]`.
  - `llm_generators.py`: `LLMQuestionGenerator` — plain `LLM.predict` on
    `DEFAULT_SUB_QUESTION_PROMPT_TMPL` + `SubQuestionOutputParser` (`output_parser.py` parses
    JSON-markdown into `List[SubQuestion]`; raises on absent JSON).
  - `OpenAIQuestionGenerator` — same package; uses function calling, outputting the
    `SubQuestionList` schema. Its verbatim prompt (from the Query Transform Cookbook):

    > "You are a world class state of the art agent. You have access to multiple tools, each
    > representing a different data source or API… Your purpose is to help answer a complex
    > user question by generating a list of sub questions that can be answered by the tools.
    > Guidelines: be as specific as possible; sub questions relevant to the user question;
    > answerable by the tools; multiple sub questions per tool allowed; tools specified by
    > name; don't use a tool if not relevant. Output the list of sub questions by calling the
    > SubQuestionList function."

  - `prompts.py` ships few-shot `example_output` of the Uber-vs-Lyft 10-K style
    (one sub-question per (metric, tool) pair).
- **Execution**: `_aquery` does `sub_questions = await self._question_gen.agenerate(...)` then
  `qa_pairs_all = await asyncio.gather(*[self._aquery_subq(sub_q) for sub_q in sub_questions])`
  — **flat, independent, parallel** sub-questions; failures filtered out (partial-failure
  handling); each `SubQuestionAnswerPair` → `_construct_node`; final answer via
  `self._response_synthesizer.asynthesize(...)` over those nodes + collected source nodes.
  `use_async` selects parallel vs sequential execution.
- **No dependency mode**: sub-questions cannot reference each other's answers — the model is
  not re-invoked between them. Contrast with self-ask/IRCoT where later sub-questions are
  conditioned on earlier answers.
  Sources: https://github.com/run-llama/llama_index/blob/main/llama-index-core/llama_index/core/query_engine/sub_question_query_engine.py ,
  https://github.com/run-llama/llama_index/blob/main/llama-index-core/llama_index/core/question_gen/types.py ,
  https://github.com/run-llama/llama_index/blob/main/llama-index-core/llama_index/core/question_gen/llm_generators.py ,
  https://github.com/run-llama/llama_index/blob/main/llama-index-core/llama_index/core/question_gen/prompts.py ,
  https://github.com/run-llama/llama_index/issues/15080 (verbatim `_aquery` body),
  https://developers.llamaindex.ai/python/examples/query_transformations/query_transform_cookbook/

### 2.9 DSPy multi-hop decomposition (current practice)

- No `dspy.Baleen` builtin in current DSPy. The canonical artifact is `SimplifiedBaleen`
  (`tests/examples/test_baleen.py`), a ~20-line user module:

  ```python
  class GenerateSearchQuery(dspy.Signature):
      """Write a simple search query that will help answer a complex question."""
      context = dspy.InputField(desc="may contain relevant facts")
      question = dspy.InputField()
      query = dspy.OutputField()

  class SimplifiedBaleen(dspy.Module):
      def __init__(self, passages_per_hop=3, max_hops=2):
          self.generate_query = [dspy.ChainOfThought(GenerateSearchQuery) for _ in range(max_hops)]
          self.retrieve = dspy.Retrieve(k=passages_per_hop)
          self.generate_answer = dspy.ChainOfThought(GenerateAnswer)
      def forward(self, question):
          context = []
          for hop in range(self.max_hops):
              query = self.generate_query[hop](context=context, question=question).query
              passages = self.retrieve(query).passages
              context = deduplicate(context + passages)
          pred = self.generate_answer(context=context, question=question)
          return dspy.Prediction(context=context, answer=pred.answer)
  ```

  Note the per-hop `ChainOfThought` instance list, accumulated deduplicated context, and
  fixed `max_hops` — a *sequential dependent* decomposition.
- Current docs tutorial (`dspy.ai/current/tutorials/multihop_search`, source
  `docs/docs/tutorials/multihop_search/index.ipynb`) uses an even simpler `Hop` module:
  `dspy.ChainOfThought('claim, notes -> query')` +
  `dspy.ChainOfThought('claim, notes, context -> new_notes: list[str], titles: list[str]')`,
  looped `num_hops=4`, optimized with `dspy.MIPROv2(metric=top5_recall, auto="medium")`.
- Optimizers seen in the wild: `BootstrapFewShot` (compiled_baleen w/ teacher +
  `validate_context_and_answer_and_hops` metric), `MIPROv2` (multihop tutorial), and RL-style
  training in `dspy.ai/tutorials/rl_multihop/` (`ResearchHop`: signature
  `"claim, key_facts -> followup_search_query"` + `"claim, key_facts, new_search_results ->
  new_key_facts"`; ~18h training lifted dev recall 61.8%→66.2%).
- `dspy.ReAct` is the alternative when the hop count shouldn't be fixed a priori.
  Sources: https://github.com/stanfordnlp/dspy/blob/a2b01f34/tests/examples/test_baleen.py ,
  https://dspy.ai/current/tutorials/multihop_search/ , https://dspy.ai/tutorials/rl_multihop/ ,
  https://github.com/stanfordnlp/dspy/blob/87ea3ac/docs/assertions.md (assertion examples:
  query length <100 chars, query distinctness vs previous hops — cheap constraint patterns)

### 2.10 NVIDIA implementations

- **GenerativeAIExamples** (`RAG/examples/advanced_rag/query_decomposition_rag/`): a *custom
  LangChain agent* that recursively decomposes; tools = `search` (standard RAG over a
  sub-question) + `math`; Llama-3-70B-Instruct via NVIDIA API Catalog; agent loops until it
  has enough to answer. Deploy via
  `deploy/compose/rag-app-query-decomposition-agent.yaml`.
  Sources: https://github.com/NVIDIA/GenerativeAIExamples/blob/main/RAG/examples/advanced_rag/query_decomposition_rag/README.md ,
  https://nvidia.github.io/GenerativeAIExamples/0.7.0/query-decomposition.html
- **NVIDIA RAG Blueprint** (NVIDIA-AI-Blueprints/rag): env-flagged pipeline
  `ENABLE_QUERY_DECOMPOSITION=true`, `MAX_RECURSION_DEPTH=3` (helm values.yaml). Documented
  core algorithm:
  1. Subquery generation (LLM);
  2. per recursion depth: process each subquery independently, **rewrite queries with
     accumulated context** (this is the dependent-query mechanism), retrieve + **rank**
     documents (reranker), generate focused answers, collect contexts;
  3. follow-up generation for missing information;
  4. **termination check**: stop when no follow-up needed OR max depth hit;
  5. final synthesis.
  Constraints: requires `use_kb=true`; single-collection only.
  Sources: https://docs.nvidia.com/rag/latest/query_decomposition.html ,
  https://github.com/NVIDIA-AI-Blueprints/rag/blob/main/deploy/helm/nvidia-blueprint-rag/values.yaml ,
  https://github.com/pinecone-io/nvidia-rag/blob/main/docs/query_decomposition.md (mirrored doc)

### 2.11 Anthropic Agent Skills spec (SKILL.md)

- Repo: github.com/anthropics/skills — `./spec` (spec text), `./skills` (examples incl. the
  production document skills docx/pdf/pptx/xlsx), `./template`. Published spec:
  agentskills.io/specification.
- **Required frontmatter**: `name` (lowercase kebab) + `description`. Optional: `license`,
  `compatibility`/`allowed-tools`, `metadata`.
- **description is the trigger**: agents decide to load a skill primarily off `description`;
  it must carry *what it does AND when to use it* (~<100 words); Anthropic's own skill-creator
  advises being "slightly pushy" because skills under-trigger.
- **Progressive disclosure (3 levels)**: (1) name+description always in context (~100 tokens);
  (2) SKILL.md body loaded on trigger (keep <500 lines); (3) bundled `scripts/`,
  `references/`, `assets/` loaded on demand — scripts execute without entering context.
- Activation model is soft-trigger + explicit invocation; no per-skill runtime hooks beyond
  tool restrictions.
  Sources: https://github.com/anthropics/skills/blob/HEAD/README.md ,
  https://anthropics-skills.mintlify.app/spec/overview ,
  https://anthropics-skills.mintlify.app/creating-skills/frontmatter ,
  https://github.com/anthropics/skills/blob/da20c925/skills/skill-creator/SKILL.md
- **In-the-wild decomposition skills** (for format calibration):
  - `dandaka/skills/deep-research/SKILL.md` — description includes explicit *when-NOT-to-use*
    ("Do NOT use for simple factual questions answerable in one search"); body: "Break the
    question into 3-5 sub-questions", breadth-first-then-narrow search order, per-mode
    budgets (standard ~5x chat tokens, deep ~15x).
  - `tolmachevmaxim/deep-research-skill` — phased pipeline "Decompose into 4-8 sub-queries →
    3-4 parallel research agents → adversarial verification → synthesis", with 3 modes scaled
    by sub-query count.
  - `wyattowalsh/agents` research SKILL.md — "Decompose query into 2-5 sub-questions",
    complexity rubric, plan gate before dispatch.
  - microsoft/vscode-team-kit research SKILL.md — orchestrator that must NOT call search tools
    itself; delegates all investigation to subagents.
  - wshobson/agents — large plugin marketplace (92 plugins / 181 skills); I found **no
    dedicated query-decomposition skill** in its catalog; closest is `rag-implementation`
    under LLM Application Development. anthropics/skills likewise has none.
  Sources: https://github.com/dandaka/skills/blob/main/deep-research/SKILL.md ,
  https://github.com/tolmachevmaxim/deep-research-skill ,
  https://raw.githubusercontent.com/wyattowalsh/agents/main/skills/research/SKILL.md ,
  https://github.com/wshobson/agents/blob/main/docs/agent-skills.md

### 2.12 Agentic-search guidance (primary writeups)

- **Anthropic, "Building effective agents"** (Dec 2024): "find the simplest solution
  possible, and only increase complexity when needed… agentic systems often trade latency and
  cost for better task performance." Prompt chaining suits cleanly-decomposable fixed
  subtasks; **orchestrator-workers** when subtasks can't be predicted in advance; retrieval +
  in-context examples alone are "usually enough" for many apps.
- **Anthropic, "How we built our multi-agent research system"** (Jun 2025):
  - Multi-agent beat single-agent by **90.2%** on Anthropic's internal research eval;
    excels at **breadth-first queries with multiple independent directions** (the S&P-500
    board-members example: single agent failed with slow sequential searches).
  - **Cost**: agents ≈4× chat tokens; multi-agent ≈**15×** chat tokens. Token usage explains
    80% of BrowseComp performance variance (tool calls + model choice the rest).
  - **Effort-scaling rules embedded in the orchestrator prompt**: simple fact-finding → 1
    agent / 3–10 tool calls; direct comparisons → 2–4 subagents / 10–15 calls each; complex
    research → >10 subagents with divided responsibilities. Over-investment on simple queries
    was an observed failure mode.
  - Parallel tool calling cut research time up to 90% (lead spawns 3–5 subagents at once;
    subagents run 3+ tools in parallel).
  - Decomposition **hurts** when subtasks need shared context (their example: coding) —
    independent context windows can't carry it.
  Sources: https://www.anthropic.com/engineering/building-effective-agents ,
  https://www.anthropic.com/engineering/multi-agent-research-system

## 3. Cross-cutting findings

- **Two structural families**: (a) *flat/independent* fan-out — one planner call emits all
  sub-questions, executed in parallel, synthesized after (LlamaIndex, Anthropic subagents,
  bandit paper's fixed decomposition). (b) *sequential/dependent* chain — next sub-question is
  conditioned on previous answers (self-ask, IRCoT, DSPy hops, NVIDIA context-rewriting,
  ReWOO-style `#E` variable references, Decomposed Prompting's sub-task handlers). Family (b)
  is required for bridge/multi-hop questions where the entity in hop 2 is the answer of hop 1;
  family (a) suffices for multi-aspect/comparison/breadth queries and parallelizes cleanly.
- **When it helps**: breadth-first/multi-facet and multi-hop questions where evidence sits in
  different chunks/documents (Anthropic 90.2%; RERC SOTA; DecompRC interpretability). Also as
  an *evaluation harness* — sub-question coverage is used to score RAG answers
  (arXiv:2410.15531).
- **When it hurts / failure modes**:
  - Cascading errors: a wrong intermediate answer poisons all downstream sub-questions
    (sequential family); triplet/structured decompositions are more robust than free-text
    iterative ones (noted in the knowledge-editing literature, openreview LF Hv1wzUqb).
  - Decontextualized sub-questions: a standalone rewrite loses referents; NVIDIA's fix is
    rewriting each sub-query with accumulated context.
  - Over-decomposition: more retrieval calls, more noise, context-window pressure —
    the bandit paper exists precisely because fixed top-k per sub-query wastes budget;
    Anthropic's "overinvestment in simple queries" failure mode; Adaptive-RAG's whole premise.
  - Synthesis contradictions: merged sub-answers conflict; needs an aggregation/critic step
    (DecompRC rescoring, RERC Comparator, synthesizer nodes).
- **Cost/latency**: decomposition multiplies LLM calls (Anthropic: ~4×/15×). Controls seen in
  primary sources: complexity classifier upfront (Adaptive-RAG), hard caps (num_hops,
  MAX_RECURSION_DEPTH=3, max_iter=5, budget b), LM-decided termination (self-ask's "final
  answer", NVIDIA's "no follow-up needed" check), and bandit reward signals for
  per-sub-query retrieval depth.
- **Number of sub-queries**: no paper fixes an optimal count; practice converges on small:
  Anthropic scaling rules (1 agent for fact-finding → 2–4 for comparisons → 10+ only for
  complex research); community skills say 2–5 or 3–5 or 4–8 by mode; DSPy tutorials use 2–4
  hops; LlamaIndex leaves it unbounded (prompt-encouraged, JSON-parsed).
- **Stopping criteria**: (i) model self-terminates (self-ask final-answer token, IRCoT answer
  emission); (ii) sufficiency check / no-new-information (NVIDIA follow-up generation);
  (iii) budget exhaustion (bandit b, depth/hop caps); (iv) never start (Adaptive-RAG gate).
- **Evidence quality**: the interpretability benefit of explicit sub-questions is a repeated
  claim (DecompRC, ONUS, RERC "evidence path") — decomposition doubles as an audit trail,
  which matters for any system that must cite verbatim evidence.

## 4. Implications for a subquery skill (generic)

- **Support both shapes**: a flat parallel fan-out (independent sub-queries → gather →
  synthesize) *and* a sequential mode where sub-question n+1 may interpolate answers from
  previous hops (self-ask style). Bridge-type questions fail under flat-only decomposition.
- **Structured output over free text**: emit `List[{sub_question, target/dependency}]`
  (LlamaIndex `SubQuestion`/`SubQuestionList` schema); parse via constrained JSON or
  function-calling-style schema; fall back to treating the whole query as one sub-question on
  parse failure.
- **Template/scaffold prompting travels well**: self-ask's `Follow up:` / `Intermediate
  answer:` markers and LlamaIndex's few-shot JSON exemplar both show that a rigid, parseable
  scaffold beats loose instruction — and gives free interpretability.
- **Bound the fan-out**: enforce a cap in the prompt AND in code (practice: 2–5 for simple
  decomposition, 4–8 for deep research; Anthropic's per-complexity tiers). Skills in the wild
  consistently encode an explicit budget in SKILL.md bodies.
- **Gate decomposition**: include an explicit "don't decompose" path (Adaptive-RAG-style
  complexity check, or the self-ask `Are follow up questions needed here:` decision) — every
  sub-query costs at least one retrieval + one generation call.
- **Decontextualize for retrieval, not for synthesis**: each issued sub-query should be
  self-contained (rewritten with accumulated context, NVIDIA-style) while the synthesizer sees
  the original question + all QA pairs.
- **Per-sub-query depth should be adaptive**: fixed top-k wastes budget (bandit paper:
  +35% precision from allocating retrieval depth by observed relevance); at minimum, dedupe
  and cap total chunks before synthesis.
- **Define stopping criteria explicitly**: pick from {model emits final answer, no new
  information found, depth/budget cap}; log which criterion fired — needed for cost telemetry.
- **Keep the audit trail**: persist sub-questions + their retrieved coordinates/answers as
  first-class output; downstream verification and the "sub-question coverage" eval metric
  both consume it.
- **Failure tolerance**: allow partial failure of sub-queries (LlamaIndex filters failed
  pairs; synthesizer proceeds on the remainder) rather than all-or-nothing.
