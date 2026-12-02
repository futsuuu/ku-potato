(readField) => {
  const choiceSelector = 'input:is([type="radio"], [type="checkbox"])';
  const nonText = "input, textarea, select, button, script, style, [hidden], .lms-required";
  const readText = (root, excluded = new Set()) => {
    const visit = (node) => {
      if (node.nodeType === Node.TEXT_NODE) return node.textContent;
      if (!(node instanceof Element) || excluded.has(node) || node.matches(nonText)) return "";
      if (node.matches("br")) return " ";
      return [...node.childNodes].map(visit).join("");
    };
    return visit(root).replace(/\s+/g, " ").trim();
  };

  const questions = [
    ...document.querySelectorAll("form#prvrForm #lms-centerinVox > .lms-category-title"),
  ]
    .map((section) => {
      const heading = section.querySelector(":scope > h3");
      const body = section.querySelector(":scope > p.box02");
      if (!heading || !body) return null;
      const prompt = readText(heading);
      if (!prompt) return null;

      const controls = [...section.querySelectorAll(choiceSelector)];
      const optionElements = new Set();
      const choices = controls
        .map((input) => {
          // KU-LMS wraps each choice's control and visible label in a nobr.
          const line = input.closest("nobr");
          const label = [...(input.labels || [])].find((label) => section.contains(label));
          const option =
            line && section.contains(line) && line.querySelectorAll(choiceSelector).length === 1
              ? line
              : label;
          if (!option || optionElements.has(option)) return "";
          optionElements.add(option);
          return readText(option);
        })
        .filter(Boolean);

      let kind = "unknown";
      if (controls.length) {
        if (controls.every((input) => input.type === "radio")) kind = "single-choice";
        if (controls.every((input) => input.type === "checkbox")) kind = "multiple-choice";
      } else if (section.querySelector('textarea, input[type="text"], input[type="number"]')) {
        kind = "free-response";
      }
      return {
        prompt,
        // A read-only view may show submitted answers instead of controls.
        // In that case keep the heading, not text from the answer area.
        description: kind !== "unknown" ? readText(body, optionElements) || null : null,
        required: !!heading.querySelector(".lms-required"),
        kind,
        choices,
      };
    })
    .filter(Boolean);
  return {
    anonymity: readField("匿名種別"),
    publicationPeriod: readField("公開期間"),
    resultsAvailableAt: readField("結果の公開日時"),
    correctionPolicy: readField("提出後の訂正"),
    questions,
  };
};
