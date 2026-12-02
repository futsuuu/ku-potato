(readField) => {
  const text = (e) => (e?.innerText || "").replace(/\s+/g, " ").trim();
  const editable = [
    ...document.querySelectorAll('button, input[type="submit"], input[type="button"]'),
  ].some(
    (button) =>
      (text(button) || button.value) === "提出" &&
      !button.disabled &&
      button.getClientRects().length,
  );
  const answerAllowed = (id, selector) => {
    const section = document.getElementById(id);
    const input = section?.querySelector(selector);
    // KU-LMS hides the file input itself behind a custom chooser button.
    if (section?.getClientRects().length && input && !input.disabled && !input.readOnly)
      return true;
    return editable ? false : null;
  };
  return {
    status: readField("状況"),
    submissionPeriod: readField("提出期間"),
    correctionPolicy: readField("提出後の訂正"),
    promptHtml: document.querySelector("#HTMLEditor_subject")?.innerHTML.trim() || null,
    textAnswerAllowed: answerAllowed("text_input", 'textarea[name="answer"]'),
    fileAnswerAllowed: answerAllowed("file_input", 'input[type="file"]'),
    fileLimit: text(document.querySelector("#file_input p.cs_bottom5")),
  };
};
