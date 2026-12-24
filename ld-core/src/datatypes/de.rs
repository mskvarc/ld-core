use rdfx::{Interpretation, RDF_LANG_STRING, interpretation::ReverseInterpretation};

use crate::{
	Context, FromLinkedDataError, LinkedDataDeserializePredicateObjects,
	LinkedDataDeserializeSubject,
};

macro_rules! deserialize_datatype {
	($($ty:ty : $iri:ident),*) => {
		$(
			impl<I: Interpretation> LinkedDataDeserializeSubject<I> for $ty
			where
				I: ReverseInterpretation,
				I::Resource: rdfx::Resource,
			{
				fn deserialize_subject_in<D>(
					interpretation: &I,
					_dataset: &D,
					_graph: Option<&I::Resource>,
					resource: &I::Resource,
					context: Context<I>
				) -> Result<Self, FromLinkedDataError>
				where
					D: rdfx::dataset::PatternMatchingDataset<Subject = I::Resource>
				{
					let mut literal_ty = None;
					for l in interpretation.literals_of(resource) {
						match &l.type_ {
							rdfx::CowLiteralType::Any(ty) => {
								let ty_iri = ty.as_iri();
								if ty_iri.as_str() == xsd_rs::$iri.as_str() {
									return match xsd_rs::ParseXsd::parse_xsd(&l.value) {
										Ok(value) => Ok(value),
										Err(_) => Err(FromLinkedDataError::InvalidLiteral(
											context.into_iris(interpretation)
										))
									}
								}

								literal_ty = Some(ty_iri.into())
							}
							rdfx::CowLiteralType::LangString(_)
							| rdfx::CowLiteralType::DirLangString { .. } => {
								literal_ty = Some(RDF_LANG_STRING.into())
							}
						}
					}

					match literal_ty {
						Some(ty) => {
							Err(FromLinkedDataError::LiteralTypeMismatch {
								context: context.into_iris(interpretation),
								expected: Some(Box::new(xsd_rs::$iri.into())),
								found: Box::new(ty)
							})
						}
						None => {
							Err(FromLinkedDataError::ExpectedLiteral(
								context.into_iris(interpretation)
							))
						}
					}
				}
			}

			impl<I: Interpretation> LinkedDataDeserializePredicateObjects<I> for $ty
			where
				I: ReverseInterpretation,
				I::Resource: rdfx::Resource,
			{
				fn deserialize_objects_in<'a, D>(
					interpretation: &I,
					dataset: &D,
					graph: Option<&I::Resource>,
					objects: impl IntoIterator<Item = &'a <I as Interpretation>::Resource>,
					context: Context<I>
				) -> Result<Self, FromLinkedDataError>
				where
					<I as Interpretation>::Resource: 'a,
					D: rdfx::dataset::PatternMatchingDataset<Subject = I::Resource>
				{
					let mut error = None;

					for o in objects {
						match Self::deserialize_subject_in(interpretation, dataset, graph, o, context) {
							Ok(value) => return Ok(value),
							Err(e) => error = Some(e)
						}
					}

					Err(error.unwrap_or_else(|| {
						FromLinkedDataError::MissingRequiredValue(
							context.into_iris(interpretation)
						)
					}))
				}
			}
		)*
	};
}

deserialize_datatype!(
	u8: XSD_UNSIGNED_BYTE,
	u16: XSD_UNSIGNED_SHORT,
	u32: XSD_UNSIGNED_INT,
	u64: XSD_UNSIGNED_LONG,
	i8: XSD_BYTE,
	i16: XSD_SHORT,
	i32: XSD_INT,
	i64: XSD_LONG,
	String: XSD_STRING,
	xsd_rs::DateTime: XSD_DATE_TIME
);

#[cfg(test)]
mod test {
	use std::{borrow::Cow, iter, option};

	use iri_rs::{Iri, IriBuf};
	use rdfx::{CowLiteral, Datatype, Literal, LiteralRef, dataset::IndexedBTreeDataset};

	use super::*;

	/// Interpretation in which every resource denotes the same literal.
	struct OneLiteral(Literal);

	impl Interpretation for OneLiteral {
		type Resource = usize;

		fn iri(&self, _iri: Iri<&str>) -> Option<usize> {
			None
		}

		fn literal<'a>(&self, _literal: impl Into<LiteralRef<'a>>) -> Option<usize> {
			None
		}
	}

	impl ReverseInterpretation for OneLiteral {
		type Iris<'a> = iter::Empty<Cow<'a, IriBuf>>;
		type Literals<'a> = option::IntoIter<CowLiteral<'a>>;

		fn iris_of<'a>(&'a self, _resource: &'a usize) -> Self::Iris<'a> {
			iter::empty()
		}

		fn literals_of<'a>(&'a self, _resource: &'a usize) -> Self::Literals<'a> {
			Some(self.0.as_cow()).into_iter()
		}
	}

	fn read<T: LinkedDataDeserializeSubject<OneLiteral>>(
		value: &str,
		ty: Iri<&'static str>,
	) -> Result<T, FromLinkedDataError> {
		let interpretation = OneLiteral(Literal::new(value, Datatype::new(ty.into()).unwrap()));
		T::deserialize_subject(&interpretation, &IndexedBTreeDataset::new(), None, &0)
	}

	macro_rules! check_integers {
		($($ty:ident : $iri:ident),*) => {
			$(
				for zero in ["0", "+0", "-0", "-00"] {
					assert_eq!(read::<$ty>(zero, xsd_rs::$iri).unwrap(), 0, "{zero}");
				}

				for n in [$ty::MIN, $ty::MAX] {
					assert_eq!(read::<$ty>(&n.to_string(), xsd_rs::$iri).unwrap(), n);
				}

				let too_large = (i128::from($ty::MAX) + 1).to_string();
				let too_small = (i128::from($ty::MIN) - 1).to_string();
				for invalid in ["", "-", "1.0", " 1", &too_large, &too_small] {
					assert!(
						matches!(
							read::<$ty>(invalid, xsd_rs::$iri),
							Err(FromLinkedDataError::InvalidLiteral(_))
						),
						"{invalid:?}"
					);
				}
			)*
		};
	}

	#[test]
	fn integers_follow_the_xsd_lexical_space() {
		check_integers!(
			u8: XSD_UNSIGNED_BYTE,
			u16: XSD_UNSIGNED_SHORT,
			u32: XSD_UNSIGNED_INT,
			u64: XSD_UNSIGNED_LONG,
			i8: XSD_BYTE,
			i16: XSD_SHORT,
			i32: XSD_INT,
			i64: XSD_LONG
		);
	}
}
