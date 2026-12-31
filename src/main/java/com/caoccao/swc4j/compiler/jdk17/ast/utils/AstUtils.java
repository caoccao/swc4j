/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.utils;

import com.caoccao.swc4j.ast.clazz.Swc4jAstComputedPropName;
import com.caoccao.swc4j.ast.clazz.Swc4jAstGetterProp;
import com.caoccao.swc4j.ast.clazz.Swc4jAstKeyValueProp;
import com.caoccao.swc4j.ast.clazz.Swc4jAstMethodProp;
import com.caoccao.swc4j.ast.clazz.Swc4jAstSetterProp;
import com.caoccao.swc4j.ast.expr.*;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstBigInt;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNumber;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstStr;
import com.caoccao.swc4j.ast.interfaces.*;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsGetterSignature;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsMethodSignature;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsPropertySignature;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsQualifiedName;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsSetterSignature;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.utils.JsNumberUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;
import com.caoccao.swc4j.span.Swc4jSpan;

/**
 * Utility class for AST-related operations.
 */
public final class AstUtils {
    private AstUtils() {
    }

    /**
     * Read a member name without evaluating its type, including in recursive type literals.
     *
     * @param compiler the compiler
     * @param element the member declaration
     * @return the name or null for an unnamed signature
     * @throws Swc4jByteCodeCompilerException if a computed name is not constant
     */
    public static String extractSignatureName(ByteCodeCompiler compiler, ISwc4jAstTsTypeElement element)
            throws Swc4jByteCodeCompilerException {
        if (element instanceof Swc4jAstTsMethodSignature method) {
            return extractSignatureName(compiler, method.getKey());
        }
        if (element instanceof Swc4jAstTsPropertySignature property) {
            return extractSignatureName(compiler, property.getKey());
        }
        if (element instanceof Swc4jAstTsGetterSignature getter) {
            return extractSignatureName(compiler, getter.getKey());
        }
        if (element instanceof Swc4jAstTsSetterSignature setter) {
            return extractSignatureName(compiler, setter.getKey());
        }
        return null;
    }

    /**
     * Extracts an arrow expression from possibly parenthesized expression.
     *
     * @param expr the expression to unwrap
     * @return the arrow expression, or null if not an arrow expression
     */
    public static Swc4jAstArrowExpr extractArrowExpr(ISwc4jAstExpr expr) {
        if (expr instanceof Swc4jAstArrowExpr arrowExpr) {
            return arrowExpr;
        }
        if (expr instanceof Swc4jAstParenExpr parenExpr) {
            return extractArrowExpr(parenExpr.getExpr());
        }
        return null;
    }

    /**
     * Extracts a class expression from possibly parenthesized expression.
     *
     * @param expr the expression to unwrap
     * @return the class expression, or null if not a class expression
     */
    public static Swc4jAstClassExpr extractClassExpr(ISwc4jAstExpr expr) {
        if (expr instanceof Swc4jAstClassExpr classExpr) {
            return classExpr;
        }
        if (expr instanceof Swc4jAstParenExpr parenExpr) {
            return extractClassExpr(parenExpr.getExpr());
        }
        return null;
    }

    /**
     * Extracts a function expression from possibly parenthesized expression.
     *
     * @param expr the expression to unwrap
     * @return the function expression, or null if not a function expression
     */
    public static Swc4jAstFnExpr extractFunctionExpr(ISwc4jAstExpr expr) {
        if (expr instanceof Swc4jAstFnExpr fnExpr) {
            return fnExpr;
        }
        if (expr instanceof Swc4jAstParenExpr parenExpr) {
            return extractFunctionExpr(parenExpr.getExpr());
        }
        return null;
    }

    /**
     * Get the name of a member of an object literal.
     *
     * @param prop the member
     * @return the name, or null for a spread object and for a name that the program calculates
     */
    public static String extractMemberName(ISwc4jAstPropOrSpread prop) {
        return prop instanceof Swc4jAstKeyValueProp keyValueProp ? extractPropertyName(keyValueProp.getKey())
                : prop instanceof Swc4jAstMethodProp methodProp ? extractPropertyName(methodProp.getKey())
                : prop instanceof Swc4jAstGetterProp getterProp ? extractPropertyName(getterProp.getKey())
                : prop instanceof Swc4jAstSetterProp setterProp ? extractPropertyName(setterProp.getKey())
                : prop instanceof Swc4jAstIdent ident ? ident.getSym() : null;
    }

    /**
     * Get the name of a property.
     *
     * @param propName the key of a member, a property or a pattern
     * @return the name, or null if the program calculates it
     */
    public static String extractPropertyName(ISwc4jAstPropName propName) {
        if (propName instanceof Swc4jAstIdentName identName) {
            return identName.getSym();
        } else if (propName instanceof Swc4jAstComputedPropName computedPropName) {
            ISwc4jAstExpr expr = stripParentheses(computedPropName.getExpr());
            if (expr instanceof Swc4jAstTpl tpl && tpl.getExprs().isEmpty() && tpl.getQuasis().size() == 1) {
                return tpl.getQuasis().get(0).getCooked().orElse(null);
            }
            return expr instanceof Swc4jAstStr || expr instanceof Swc4jAstNumber || expr instanceof Swc4jAstBigInt
                    ? extractPropertyName((ISwc4jAstPropName) expr) : null;
        } else if (propName instanceof Swc4jAstStr str) {
            return str.getValue();
        } else if (propName instanceof Swc4jAstNumber number) {
            return JsNumberUtils.toString(number.getValue());
        } else if (propName instanceof Swc4jAstBigInt bigInt) {
            return bigInt.getValue().toString();
        }
        return null;
    }

    /**
     * Extracts a fully qualified name from a TypeScript entity name.
     * Handles both simple identifiers and qualified names (e.g., com.example.MyClass).
     *
     * @param entityName the entity name to extract the qualified name from
     * @return the fully qualified name, or null if cannot be extracted
     */
    public static String extractQualifiedName(ISwc4jAstTsEntityName entityName) {
        if (entityName instanceof Swc4jAstIdent ident) {
            return ident.getSym();
        } else if (entityName instanceof Swc4jAstTsQualifiedName qualifiedName) {
            String leftPart = extractQualifiedName(qualifiedName.getLeft());
            if (leftPart != null) {
                return leftPart + "." + qualifiedName.getRight().getSym();
            }
        }
        return null;
    }

    /**
     * Extracts a qualified type name from an expression.
     * Supports identifiers, member expressions and parentheses.
     *
     * @param expr the expression
     * @return qualified name or null when unsupported
     */
    public static String extractQualifiedName(ISwc4jAstExpr expr) {
        ISwc4jAstExpr innerExpr = stripParentheses(expr);
        if (innerExpr instanceof Swc4jAstIdent ident) {
            return ident.getSym();
        } else if (innerExpr instanceof Swc4jAstMemberExpr memberExpr) {
            String objPart = extractQualifiedName(memberExpr.getObj());
            if (objPart != null && memberExpr.getProp() instanceof Swc4jAstIdentName propIdent) {
                return objPart + "." + propIdent.getSym();
            }
        }
        return null;
    }

    /**
     * Resolve a computed key when its value is a constant or an enum member.
     *
     * @param compiler the compiler
     * @param key the property name
     * @return the name or null for a dynamic key
     * @throws Swc4jByteCodeCompilerException if the expression is invalid
     */
    public static String extractPropertyName(ByteCodeCompiler compiler, ISwc4jAstPropName key)
            throws Swc4jByteCodeCompilerException {
        String name = extractPropertyName(key);
        if (name == null && key instanceof Swc4jAstComputedPropName computed) {
            return getConstantName(compiler, computed.getExpr());
        }
        return name;
    }

    /**
     * Resolve a property key without evaluating a dynamic expression.
     *
     * @param compiler the compiler
     * @param expr     the key expression
     * @return the string representation of a constant name, or null for a dynamic key
     * @throws Swc4jByteCodeCompilerException if the expression is invalid
     */
    public static String getConstantName(ByteCodeCompiler compiler, ISwc4jAstExpr expr)
            throws Swc4jByteCodeCompilerException {
        Object value = TypeGuardUtils.getValue(compiler, LiteralUtils.getConstantValue(compiler, expr));
        return value instanceof String name ? name
                : value instanceof java.math.BigDecimal number ? JsNumberUtils.toString(number.doubleValue()) : null;
    }

    /**
     * Get the name of a member of an interface or an object type.
     *
     * @param compiler the compiler
     * @param key      the key of the member
     * @return the name
     * @throws Swc4jByteCodeCompilerException if the name is no constant
     */
    public static String extractSignatureName(ByteCodeCompiler compiler, ISwc4jAstExpr key)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAst parent = key.getParent();
        boolean computed = parent instanceof Swc4jAstTsPropertySignature property && property.isComputed()
                || parent instanceof Swc4jAstTsMethodSignature method && method.isComputed()
                || parent instanceof Swc4jAstTsGetterSignature getter && getter.isComputed()
                || parent instanceof Swc4jAstTsSetterSignature setter && setter.isComputed();
        String name = computed ? getConstantName(compiler, key)
                : key instanceof Swc4jAstIdent ident ? ident.getSym()
                : key instanceof ISwc4jAstPropName propName ? extractPropertyName(propName) : null;
        if (name == null) {
            throw new Swc4jByteCodeCompilerException(compiler.getMemory().getScopedSourceCode().getSourceCode(), key,
                    "The name of a member has to be a constant: " + getSourceText(compiler, key));
        }
        return name;
    }

    /**
     * Extracts a property name string from a super property expression.
     *
     * @param sourceCode    the source code string for error reporting
     * @param superPropExpr the super property expression AST node
     * @return the property name as a string
     * @throws Swc4jByteCodeCompilerException if the property expression is not supported
     */
    public static String extractSuperPropertyName(
            String sourceCode,
            Swc4jAstSuperPropExpr superPropExpr) throws Swc4jByteCodeCompilerException {
        if (superPropExpr.getProp() instanceof Swc4jAstIdentName identName) {
            return identName.getSym();
        }
        if (superPropExpr.getProp() instanceof Swc4jAstComputedPropName computedProp
                && computedProp.getExpr() instanceof Swc4jAstStr str) {
            return str.getValue();
        }
        throw new Swc4jByteCodeCompilerException(
                sourceCode,
                superPropExpr,
                "Computed super property expressions not yet supported");
    }

    /**
     * Get the source code of an AST node for a message.
     *
     * @param compiler the compiler
     * @param ast      the AST node
     * @return the source code, or the name of the node type if the node is not from the source code
     */
    public static String getSourceText(ByteCodeCompiler compiler, ISwc4jAst ast) {
        String sourceCode = compiler.getMemory().getScopedSourceCode().getSourceCode();
        Swc4jSpan span = ast.getSpan();
        return sourceCode != null && span.getStart() >= 0 && span.getStart() < span.getEnd()
                && span.getEnd() <= sourceCode.length()
                ? sourceCode.substring(span.getStart(), span.getEnd()) : ast.getType().name();
    }

    /**
     * Check if an expression is a string literal, which is never null.
     *
     * @param expr the expression
     * @return true for a string and a template literal
     */
    public static boolean isStringLiteral(ISwc4jAstExpr expr) {
        ISwc4jAstExpr innerExpr = stripParentheses(expr);
        return innerExpr instanceof Swc4jAstStr || innerExpr instanceof Swc4jAstTpl;
    }

    /**
     * Remove the parentheses around an expression. Unlike {@link ISwc4jAstExpr#unParenExpr()}, a sequence keeps all
     * of its expressions, because the first ones can have side effects.
     *
     * @param expr the expression
     * @return the expression in the parentheses
     */
    public static ISwc4jAstExpr stripParentheses(ISwc4jAstExpr expr) {
        while (expr instanceof Swc4jAstParenExpr parenExpr) {
            expr = parenExpr.getExpr();
        }
        return expr;
    }
}
