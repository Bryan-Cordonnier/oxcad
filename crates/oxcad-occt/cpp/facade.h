// C++ facade over OpenCascade. Every function throws on failure; cxx turns that into a Rust error.
#pragma once
#include "rust/cxx.h"
#include <Standard_Failure.hxx>
#include <Standard_Type.hxx>
#include <TopTools_IndexedDataMapOfShapeListOfShape.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopoDS_Shape.hxx>
#include <cstdint>
#include <exception>
#include <memory>
#include <string>

namespace rust::behavior {
// OpenCascade 7.x exceptions do not derive from std::exception: cxx's default handler would abort.
template <typename Try, typename Fail>
static void trycatch(Try &&func, Fail &&fail) noexcept try {
  func();
} catch (const Standard_Failure &e) {
  fail(std::string(e.DynamicType()->Name()) + ": " + e.GetMessageString());
} catch (const std::exception &e) {
  fail(e.what());
} catch (...) {
  fail("unknown C++ exception");
}
} // namespace rust::behavior

namespace oxcad {

struct Point;
struct Segment;
struct Tool;
struct EdgeFaces;
struct FacePlane;
struct Output;
struct RawMesh;
enum class Boolean : std::uint8_t;

// Immutable solid with its numbered faces and edges (numbers are only valid for this shape).
struct Shape {
  explicit Shape(const TopoDS_Shape &s);
  TopoDS_Shape shape;
  TopTools_IndexedMapOfShape faces;
  TopTools_IndexedDataMapOfShapeListOfShape edges; // edge -> adjacent faces
};

Output extrude(rust::Slice<const Segment> segments, const Point &normal, const Point &sweep);
Output revolve(rust::Slice<const Segment> segments, const Point &normal, const Point &origin, const Point &axis,
               double angle);
Output fillet(const Shape &in, rust::Slice<const size_t> edges, double radius);
Output chamfer(const Shape &in, rust::Slice<const size_t> edges, double distance);
Output shell(const Shape &in, rust::Slice<const size_t> open, double thickness);
Output drill(const Shape &in, rust::Slice<const Tool> tools);
Output combine(const Shape &a, const Shape &b, Boolean kind);
std::array<double, 2> first_wall(const Shape &in, const Shape &tool, const Point &from, const Point &direction);
std::unique_ptr<Shape> group(const Shape &a, const Shape &b);
size_t solids(const Shape &in);
rust::Vec<EdgeFaces> edges(const Shape &in);
FacePlane plane(const Shape &in, size_t face);
double volume(const Shape &in);
std::array<double, 6> bounds(const Shape &in);
RawMesh tessellate(const Shape &in, double deflection, double angle);

} // namespace oxcad
