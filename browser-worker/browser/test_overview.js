(readField) => {
  const readPrecautions = () => {
    for (const title of document.querySelectorAll("#cs_centerinVox > .lms-category-title")) {
      if (title.querySelector(":scope > h3")?.innerText.trim() !== "注意事項") continue;
      const body = title.nextElementSibling;
      if (
        body?.matches("p.box01") &&
        body.getClientRects().length &&
        getComputedStyle(body).visibility === "visible"
      ) {
        return body.innerText.trim() || null;
      }
    }
    return null;
  };

  return {
    status: readField("状況"),
    questionCount: readField("問題数"),
    maximumScore: readField("満点"),
    timeLimitMinutes: readField("制限時間"),
    attemptNumber: readField("実施回数"),
    remainingAttempts: readField("実施可能回数"),
    publicationPeriod: readField("公開期間"),
    submissionDueAt: readField("テスト提出期限"),
    resultsAvailableAt: readField("結果公開日時"),
    precautions: readPrecautions(),
  };
};
