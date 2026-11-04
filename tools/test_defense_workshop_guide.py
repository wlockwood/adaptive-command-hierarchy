"""The in-app guide is the same Markdown as the repository documentation."""
import unittest


class WorkshopGuideTests(unittest.TestCase):
    def setUp(self):
        import defense_workshop_guide as guide
        self.guide=guide

    def test_structured_markdown_and_local_navigation(self):
        text='# First defense\n\nOpen **Guide**, then `Test defense`.\n\n## Place a gun\n\n1. Pick a card.\n2. Click terrain.\n\n![Overview](images/workshop-tour/01-overview.png)\n\n[Outpost detail](OUTPOST-ASSESSMENT.md#read-the-report)\n\n```powershell\npython -B tools/serve-defense-workshop.py\n```\n'
        html,toc=self.guide.render_markdown(text)
        self.assertIn('<strong>Guide</strong>',html)
        self.assertIn('<ol>',html)
        self.assertIn('<code>Test defense</code>',html)
        self.assertIn('href="/guide/outpost#read-the-report"',html)
        self.assertIn('src="/guide-assets/01-overview.png"',html)
        self.assertIn('id="place-a-gun"',html)
        self.assertIn(('place-a-gun','Place a gun'),toc)

    def test_raw_html_and_unsafe_links_are_never_active(self):
        html,_=self.guide.render_markdown('# Safe\n\n<script>alert(1)</script>\n\n[Bad](javascript:alert)\n\n![Bad](../../secret.png)\n')
        self.assertNotIn('<script>',html)
        self.assertIn('&lt;script&gt;',html)
        self.assertNotIn('href="javascript:',html)
        self.assertNotIn('src="../../',html)

    def test_fixed_pages_and_assets_reject_traversal(self):
        with self.assertRaises(KeyError):self.guide.guide_page('../../README')
        with self.assertRaises(KeyError):self.guide.guide_asset('../01-overview.png')
        with self.assertRaises(KeyError):self.guide.guide_asset('server-launch.json')

    def test_table_and_unique_section_ids(self):
        html,toc=self.guide.render_markdown('# Read a result\n\n## Evidence\n\n| Label | Meaning |\n| --- | --- |\n| Unknown | More evidence needed |\n\n## Evidence\n')
        self.assertIn('<table>',html)
        self.assertIn('<th>Meaning</th>',html)
        self.assertIn('id="evidence-2"',html)

    def test_full_page_is_accessible_and_has_workshop_return_link(self):
        page=self.guide.guide_page('start').decode('utf-8')
        self.assertIn('lang="en"',page)
        self.assertIn('href="/"',page)
        self.assertIn('href="/guide.css"',page)
        self.assertIn('<main',page)
        self.assertNotIn('<script',page)


if __name__=='__main__':unittest.main(verbosity=2)
