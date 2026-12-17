export default {
  extends: ["@commitlint/config-conventional"],
  // Dependabot bodies hold release notes with long lines.
  ignores: [(message) => message.includes("Signed-off-by: dependabot[bot]")],
  rules: {
    "body-max-line-length": [0, "always", Infinity], // disables the 100-char limit
    "header-max-length": [0, "always", Infinity], // disables the 100-char limit
  },
};
