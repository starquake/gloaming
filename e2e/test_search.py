"""Searching the gallery: the Search button in the categories' header, Ctrl+F,
or typing with the focus in the gallery. While the search has text, the
tiles of every category whose name or generator has it in them are shown,
without Surprise Me and New Wallpaper, under the title "Search Results".
"""

from harness import OFFSET, settle, wait_until
from test_gallery import caption, header_title, visible_tiles


def search_entry(s):
    return s.root().find(name="Search wallpapers", pred=lambda n: n.role != "label")


def searching(s):
    """Whether the search bar is open."""
    return search_entry(s) is not None


def nothing_found(s):
    return s.root().find(role="label", name="No Wallpapers Found") is not None


def matches(s, name, text):
    return text in name.lower() or text in (caption(s, name) or "").lower()


def test_search_button_and_escape(s):
    s.start_app()
    everything = visible_tiles(s)
    s.click(s.find("toggle button", "Search"), at=OFFSET)
    wait_until(lambda: searching(s), 5, "the search bar to open")
    s.type("drive")
    settle(lambda: header_title(s), "Search Results", "the header to say Search Results")
    names = wait_until(lambda: visible_tiles(s), 5, "the tiles found")
    assert "Drive 7" in names, names
    assert "Surprise Me" not in names and "New Wallpaper" not in names, names
    for name in names:
        assert matches(s, name, "drive"), (name, caption(s, name))
    assert len(names) < len(everything), names
    assert not nothing_found(s)

    s.key("Escape")
    settle(lambda: header_title(s), "All Wallpapers", "the header to say All Wallpapers")
    settle(lambda: searching(s), False, "the search bar to close")
    settle(lambda: visible_tiles(s), everything, "the whole gallery again")


def test_type_to_search_and_nothing_found(s):
    s.start_app()
    # The focus somewhere in the gallery, as after a click or two Tabs.
    s.key("Tab")
    focused = s.root().find(pred=lambda n: n.state("focused"))
    assert focused is not None, "nothing has the focus"
    s.type("drive")
    wait_until(lambda: searching(s), 5, "typing to open the search bar")
    settle(lambda: header_title(s), "Search Results", "the header to say Search Results")
    names = wait_until(lambda: visible_tiles(s), 5, "the tiles found")
    assert "Drive 7" in names, names

    s.type("zzq")
    settle(lambda: nothing_found(s), True, "No Wallpapers Found")
    s.find("label", "Try a different search")
    s.gone("table", "Wallpapers")


def test_search_from_a_category_and_back(s):
    s.start_app()
    categories = s.find("list", "Categories")
    s.click(s.find("label", "Planet", within=categories))
    settle(lambda: header_title(s), "Planet", "the header to say Planet")
    planets = visible_tiles(s)

    s.key("Control_L", "f")
    wait_until(lambda: searching(s), 5, "Ctrl+F to open the search bar")
    s.type("city")
    settle(lambda: header_title(s), "Search Results", "the header to say Search Results")
    names = wait_until(lambda: visible_tiles(s), 5, "the tiles found")
    cities = [n for n in names if caption(s, n).startswith("Synthwave")]
    assert "City 7" in cities, names
    for name in names:
        assert matches(s, name, "city"), (name, caption(s, name))

    # Emptied, the search gives the category back; the bar stays open.
    for _ in "city":
        s.key("BackSpace")
    settle(lambda: header_title(s), "Planet", "the header to say Planet again")
    settle(lambda: visible_tiles(s), planets, "the Planet tiles again")
    assert searching(s), "the search bar closed when its text was deleted"

    # Choosing a category while searching ends the search.
    s.type("city")
    settle(lambda: header_title(s), "Search Results", "Search Results again")
    s.click(s.find("label", "Neon", within=categories))
    settle(lambda: header_title(s), "Neon", "the header to say Neon")
    settle(lambda: searching(s), False, "the search bar to close")
    names = visible_tiles(s)
    assert names[-1] == "New Wallpaper", names
    for name in names[:-1]:
        assert caption(s, name).startswith("Neon"), (name, caption(s, name))
