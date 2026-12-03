// Validates .docx files with the Open XML SDK (Office 2019 schemas). Exit code 1 on any error.
using DocumentFormat.OpenXml;
using DocumentFormat.OpenXml.Packaging;
using DocumentFormat.OpenXml.Validation;

var failed = false;
foreach (var path in args)
{
    using var doc = WordprocessingDocument.Open(path, false);
    var validator = new OpenXmlValidator(FileFormatVersions.Office2019);
    var errors = validator.Validate(doc).ToList();
    Console.WriteLine($"{path}: {errors.Count} error(s)");
    foreach (var e in errors.Take(25))
    {
        Console.WriteLine($"  {e.Part?.Uri} {e.Path?.XPath}\n    {e.Description}");
    }
    failed |= errors.Count > 0;
}
return failed ? 1 : 0;
