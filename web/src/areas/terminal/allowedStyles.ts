/**
 * xterm.js adds `<style>` elements and `style` attributes, which the content security
 * policy blocks. Until the returned function is called, new elements do the same with
 * constructed stylesheets and the style object, which the policy allows. This changes
 * `document.createElement` itself, because parts of xterm.js ignore `documentOverride`.
 */
export function allowTerminalStyles(): () => void {
  const sheets: CSSStyleSheet[] = [];
  const create = (name: string, options?: ElementCreationOptions): HTMLElement =>
    Document.prototype.createElement.call(document, name, options);

  const createStyle = (): HTMLElement => {
    const sheet = new CSSStyleSheet();
    sheets.push(sheet);
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];

    const element = create('span');
    element.hidden = true;
    Object.defineProperty(element, 'textContent', {
      set: (rules: string) => {
        sheet.replaceSync(rules);
      },
    });
    return element;
  };

  const createPatched = (name: string, options?: ElementCreationOptions): HTMLElement => {
    if (name === 'style') {
      return createStyle();
    }
    const element = create(name, options);
    if (name !== 'span') {
      return element;
    }

    element.setAttribute = (attribute: string, value: string): void => {
      if (attribute === 'style') {
        element.style.cssText = value;
        return;
      }
      Element.prototype.setAttribute.call(element, attribute, value);
    };
    return element;
  };

  Object.defineProperty(document, 'createElement', { configurable: true, value: createPatched });

  return () => {
    Reflect.deleteProperty(document, 'createElement');
    document.adoptedStyleSheets = document.adoptedStyleSheets.filter(
      (sheet) => !sheets.includes(sheet),
    );
  };
}
